use axum::{
    extract::{DefaultBodyLimit, Query, State},
    http::{header, StatusCode},
    routing::{get, post},
    Json, Router,
};
use base64::{engine::general_purpose::STANDARD as B64, Engine as _};
use rumqttc::{AsyncClient, Event, MqttOptions, Packet, QoS, SubscribeReasonCode};
use serde::Deserialize;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use sqlx::{postgres::PgPoolOptions, PgPool, Row};
use std::{
    collections::{HashMap, HashSet, VecDeque},
    path::PathBuf,
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc,
    },
    time::Duration,
};
use tokio::sync::mpsc;
use tokio::time::{sleep, sleep_until, Instant};
use tower_http::services::ServeDir;

#[derive(Clone)]
struct AppState {
    pool: PgPool,
    tenant: String,
    mqtt_host: String,
    mqtt_port: u16,
    mqtt_user: String,
    mqtt_pass: String,
    ota_dir: PathBuf,
    hasil_dir: PathBuf,
    alarm_aktif_menit: i32,
}

#[derive(Deserialize)]
struct RingkasanQuery {
    include_synthetic: Option<bool>,
}

#[derive(Deserialize)]
struct InferensiQuery {
    device_id: Option<String>,
    rentang: Option<String>,
    include_synthetic: Option<bool>,
    limit: Option<i64>,
}

#[derive(Deserialize)]
struct UnggahOtaReq {
    versi: String,
    fw_version_code: Option<i32>,
    catatan: Option<String>,
    data_b64: String,
}

#[derive(Deserialize)]
struct KampanyeOtaReq {
    versi: String,
    device_ids: Vec<String>,
    ukuran_potongan: Option<i32>,
    jeda_ms: Option<u64>,
    allow_downgrade: Option<bool>,
    min_fw_version_code: Option<i32>,
    timeout_unduh_s: Option<i32>,
    timeout_self_test_s: Option<i32>,
    tunggu_siap_detik: Option<u64>,
    kirim_ulang_maks: Option<u8>,
    /// Jumlah maksimum potongan yang boleh belum terkonfirmasi `ota/ack` per perangkat
    /// (flow control berbasis ACK). `0` = mode lama (kirim beruntun + ronde kirim ulang).
    jendela_ack: Option<u8>,
}

type ApiErr = (StatusCode, Json<Value>);

fn err_resp(code: StatusCode, msg: impl Into<String>) -> ApiErr {
    (code, Json(json!({ "error": msg.into() })))
}

fn id_sah(dev: &str) -> bool {
    !dev.is_empty()
        && dev.len() <= 64
        && dev
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
}

fn hitung_version_code(versi: &str) -> Option<i32> {
    let inti = versi.split(['-', '+']).next()?;
    let mut bagian = inti.split('.');
    let maj: i32 = bagian.next()?.parse().ok()?;
    let min: i32 = bagian.next()?.parse().ok()?;
    let pat: i32 = bagian.next()?.parse().ok()?;
    if bagian.next().is_some() || maj < 0 || min < 0 || pat < 0 {
        return None;
    }
    maj.checked_mul(10000)?
        .checked_add(min.checked_mul(100)?)?
        .checked_add(pat)
}

fn csv_quote(s: &str) -> String {
    format!(
        "\"{}\"",
        s.replace('"', "\"\"")
            .replace('\r', " ")
            .replace('\n', " ")
    )
}

#[tokio::main]
async fn main() {
    if let Err(e) = run().await {
        eprintln!("dasbor error: {e}");
        std::process::exit(1);
    }
}

async fn hubung_db(db_url: &str) -> Result<PgPool, String> {
    let mut coba = 0u8;
    loop {
        match PgPoolOptions::new()
            .max_connections(8)
            .acquire_timeout(Duration::from_secs(10))
            .connect(db_url)
            .await
        {
            Ok(p) => return Ok(p),
            Err(e) if coba < 14 => {
                coba += 1;
                eprintln!("dasbor: DB belum siap (coba {coba}/15): {e}; ulang 2d");
                sleep(Duration::from_secs(2)).await;
            }
            Err(e) => return Err(format!("Koneksi PostgreSQL gagal: {e}")),
        }
    }
}

async fn siapkan_skema(pool: &PgPool) -> Result<(), String> {
    if std::env::var("AUTO_MIGRATE").as_deref() == Ok("0") {
        return Ok(());
    }
    let mut conn = pool
        .acquire()
        .await
        .map_err(|e| format!("Gagal acquire koneksi migrasi: {e}"))?;
    sqlx::query("SELECT pg_advisory_lock(505105)")
        .execute(&mut *conn)
        .await
        .map_err(|e| format!("Gagal advisory lock migrasi: {e}"))?;
    let mut res: Result<(), String> = Ok(());
    for (nama, sql) in [
        ("skema.sql", include_str!("../../basisdata/skema.sql")),
        ("002_state_ota.sql", include_str!("../../basisdata/migrasi/002_state_ota.sql")),
        ("003_ota_durasi.sql", include_str!("../../basisdata/migrasi/003_ota_durasi.sql")),
        (
            "004_kontrak_ota_dan_riwayat.sql",
            include_str!("../../basisdata/migrasi/004_kontrak_ota_dan_riwayat.sql"),
        ),
    ] {
        if let Err(e) = sqlx::raw_sql(sql).execute(&mut *conn).await {
            res = Err(format!("Gagal migrasi {nama}: {e}"));
            break;
        }
    }
    let _ = sqlx::query("SELECT pg_advisory_unlock(505105)")
        .execute(&mut *conn)
        .await;
    res
}

async fn run() -> Result<(), String> {
    let _ = dotenvy::dotenv();
    let db_url = std::env::var("DATABASE_URL").map_err(|_| "DATABASE_URL wajib diisi di .env")?;
    let port: u16 = std::env::var("DASBOR_PORT")
        .or_else(|_| std::env::var("PORT"))
        .unwrap_or_else(|_| "3000".into())
        .parse()
        .map_err(|_| "DASBOR_PORT tidak sah")?;
    let tenant = std::env::var("TENANT").unwrap_or_else(|_| "uji".into());
    let mqtt_host = std::env::var("MQTT_HOST").unwrap_or_else(|_| "127.0.0.1".into());
    let mqtt_port: u16 = std::env::var("MQTT_PORT")
        .unwrap_or_else(|_| "1884".into())
        .parse()
        .map_err(|_| "MQTT_PORT tidak sah")?;
    let mqtt_user = std::env::var("MQTT_USER").unwrap_or_else(|_| "platform5c".into());
    let mqtt_pass = std::env::var("MQTT_PASS").unwrap_or_default();
    let alarm_aktif_menit: i32 = std::env::var("ALARM_AKTIF_MENIT")
        .unwrap_or_else(|_| "30".into())
        .parse()
        .unwrap_or(30)
        .clamp(1, 10080);

    let ota_dir = PathBuf::from(std::env::var("OTA_DIR").unwrap_or_else(|_| "ota_bin".into()));
    let hasil_dir = PathBuf::from(std::env::var("HASIL_DIR").unwrap_or_else(|_| "hasil".into()));
    std::fs::create_dir_all(&ota_dir).map_err(|e| e.to_string())?;
    std::fs::create_dir_all(&hasil_dir).map_err(|e| e.to_string())?;

    let pool = hubung_db(&db_url).await?;
    siapkan_skema(&pool).await?;

    let web_dir = std::env::var("DASBOR_WEB_DIR").unwrap_or_else(|_| "dasbor_web".into());
    let state = AppState {
        pool,
        tenant,
        mqtt_host,
        mqtt_port,
        mqtt_user,
        mqtt_pass,
        ota_dir,
        hasil_dir,
        alarm_aktif_menit,
    };

    let st_csv = state.clone();
    tokio::spawn(async move {
        let mut interval = tokio::time::interval(Duration::from_secs(30));
        loop {
            interval.tick().await;
            let _ = ekspor_registri_csv(&st_csv).await;
        }
    });

    let app = Router::new()
        .route("/healthz", get(|| async { "ok" }))
        .route("/api/ringkasan", get(get_ringkasan))
        .route("/api/inferensi", get(get_inferensi))
        .route("/api/ota/registri", get(get_ota_registri))
        .route("/api/ota/registri.csv", get(get_ota_registri_csv))
        .route("/api/ota/unggah", post(post_ota_unggah))
        .route("/api/ota/kampanye", post(post_ota_kampanye))
        .layer(DefaultBodyLimit::max(16 * 1024 * 1024))
        .fallback_service(ServeDir::new(&web_dir))
        .with_state(state);

    let bind_host = std::env::var("DASBOR_BIND").unwrap_or_else(|_| "0.0.0.0".into());
    let listener = tokio::net::TcpListener::bind((bind_host.as_str(), port))
        .await
        .map_err(|e| format!("Gagal bind {bind_host}:{port}: {e}"))?;
    println!("dasbor: http://{bind_host}:{port} (web={web_dir})");
    axum::serve(listener, app).await.map_err(|e| e.to_string())
}

async fn get_ringkasan(
    State(st): State<AppState>,
    Query(q): Query<RingkasanQuery>,
) -> Result<([(header::HeaderName, &'static str); 1], Json<Value>), ApiErr> {
    let inc_syn = q.include_synthetic.unwrap_or(true);

    // D1 & D2: Perangkat + 3 keadaan + fw_version dari telemetri/state (bukan tabel firmware)
    let perangkat: Vec<Value> = sqlx::query_scalar(
        r#"
        SELECT to_jsonb(p) FROM (
            SELECT
                device_id,
                tenant,
                COALESCE(fw_version, '-') AS fw_version,
                COALESCE(slot_aktif, '-') AS slot_aktif,
                COALESCE(keadaan, 'offline_hilang') AS keadaan,
                COALESCE(alasan_state, '-') AS alasan_state,
                terakhir_terlihat,
                state_diperbarui,
                EXTRACT(EPOCH FROM (now() - COALESCE(terakhir_terlihat, state_diperbarui)))::bigint AS detik_sejak_terlihat
            FROM perangkat
            ORDER BY device_id ASC
        ) p
        "#,
    )
    .fetch_all(&st.pool)
    .await
    .map_err(|e| err_resp(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;

    // D5: Penghitung kesehatan penerimaan per perangkat & total
    let penghitung_dev: Vec<Value> = sqlx::query_scalar(
        r#"
        SELECT to_jsonb(c) FROM (
            SELECT
                device_id,
                COALESCE(SUM(diterima), 0)::bigint AS diterima,
                COALESCE(SUM(ditolak), 0)::bigint AS ditolak,
                COALESCE(SUM(duplikat), 0)::bigint AS duplikat,
                MAX(jam) AS jam_terakhir
            FROM penghitung
            GROUP BY device_id
            ORDER BY device_id ASC
        ) c
        "#,
    )
    .fetch_all(&st.pool)
    .await
    .map_err(|e| err_resp(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;

    let total_row = sqlx::query(
        "SELECT COALESCE(SUM(diterima),0)::bigint AS d, COALESCE(SUM(ditolak),0)::bigint AS t, COALESCE(SUM(duplikat),0)::bigint AS u FROM penghitung"
    )
    .fetch_one(&st.pool)
    .await
    .map_err(|e| err_resp(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;

    let d_tot: i64 = total_row.try_get("d").unwrap_or(0);
    let t_tot: i64 = total_row.try_get("t").unwrap_or(0);
    let u_tot: i64 = total_row.try_get("u").unwrap_or(0);

    // D5: Laju jam ini & per jam (24 bucket terakhir)
    let jam_ini_row = sqlx::query(
        "SELECT COALESCE(SUM(diterima),0)::bigint AS d, COALESCE(SUM(ditolak),0)::bigint AS t, COALESCE(SUM(duplikat),0)::bigint AS u \
         FROM penghitung WHERE jam = date_trunc('hour', now())",
    )
    .fetch_one(&st.pool)
    .await
    .map_err(|e| err_resp(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;

    let j_d: i64 = jam_ini_row.try_get("d").unwrap_or(0);
    let j_t: i64 = jam_ini_row.try_get("t").unwrap_or(0);
    let j_u: i64 = jam_ini_row.try_get("u").unwrap_or(0);

    let laju_per_jam: Vec<Value> = sqlx::query_scalar(
        r#"
        SELECT to_jsonb(l) FROM (
            SELECT
                jam,
                COALESCE(SUM(diterima), 0)::bigint AS diterima,
                COALESCE(SUM(ditolak), 0)::bigint AS ditolak,
                COALESCE(SUM(duplikat), 0)::bigint AS duplikat
            FROM penghitung
            WHERE jam >= date_trunc('hour', now()) - INTERVAL '23 hours'
            GROUP BY jam
            ORDER BY jam DESC
            LIMIT 24
        ) l
        "#,
    )
    .fetch_all(&st.pool)
    .await
    .map_err(|e| err_resp(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;

    let (sum24_d, sum24_t, sum24_u) = laju_per_jam.iter().fold((0i64, 0i64, 0i64), |acc, item| {
        (
            acc.0 + item.get("diterima").and_then(|x| x.as_i64()).unwrap_or(0),
            acc.1 + item.get("ditolak").and_then(|x| x.as_i64()).unwrap_or(0),
            acc.2 + item.get("duplikat").and_then(|x| x.as_i64()).unwrap_or(0),
        )
    });
    let r2 = |n: i64| ((n as f64 / 24.0) * 100.0).round() / 100.0;

    // D5: Surat mati terbaru (aman untuk muatan non-UTF8)
    let surat_mati: Vec<Value> = sqlx::query_scalar(
        r#"
        SELECT to_jsonb(sm) FROM (
            SELECT
                id,
                topik,
                alasan,
                COALESCE(versi_skema, '-') AS versi_skema,
                waktu_terima,
                left(encode(substring(muatan from 1 for 480), 'escape'), 160) AS cuplikan
            FROM surat_mati
            ORDER BY id DESC
            LIMIT 25
        ) sm
        "#,
    )
    .fetch_all(&st.pool)
    .await
    .map_err(|e| err_resp(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;

    // D6: Daftar alarm aktif dan riwayatnya
    let kejadian: Vec<Value> = sqlx::query_scalar(
        r#"
        SELECT to_jsonb(k) FROM (
            SELECT
                id,
                device_id,
                msg_id,
                COALESCE(jenis, 'umum') AS jenis,
                COALESCE(tingkat, 'info') AS tingkat,
                synthetic,
                waktu_terima,
                (tingkat IN ('peringatan','kritis') AND waktu_terima >= now() - make_interval(mins => $2)) AS aktif,
                muatan
            FROM kejadian
            WHERE ($1::boolean = true OR synthetic = false)
            ORDER BY waktu_terima DESC, id DESC
            LIMIT 50
        ) k
        "#,
    )
    .bind(inc_syn)
    .bind(st.alarm_aktif_menit)
    .fetch_all(&st.pool)
    .await
    .map_err(|e| err_resp(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;

    // D4: Kemajuan kampanye OTA per perangkat + lama di keadaan + deteksi mandek (>60 detik pada state transisi)
    let ota_perangkat: Vec<Value> = sqlx::query_scalar(
        r#"
        SELECT to_jsonb(o) FROM (
            SELECT
                op.kampanye_id,
                k.campaign_id,
                k.versi,
                op.device_id,
                op.keadaan,
                op.potongan_diterima,
                k.jumlah_potongan,
                COALESCE(op.alasan_gagal, '') AS alasan_gagal,
                op.state_diperbarui,
                op.diperbarui,
                EXTRACT(EPOCH FROM (now() - op.state_diperbarui))::bigint AS lama_keadaan_detik,
                (
                    op.keadaan IN ('OFFERED','DOWNLOADING','VERIFYING','READY_TO_BOOT','REBOOTING','SELF_TEST')
                    AND EXTRACT(EPOCH FROM (now() - op.diperbarui)) > 60
                ) AS mandek
            FROM ota_perangkat op
            JOIN kampanye_ota k ON k.id = op.kampanye_id
            ORDER BY op.kampanye_id DESC, op.device_id ASC
            LIMIT 50
        ) o
        "#,
    )
    .fetch_all(&st.pool)
    .await
    .map_err(|e| err_resp(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;

    Ok((
        [(header::CACHE_CONTROL, "no-store")],
        Json(json!({
            "waktu_server": chrono::Utc::now().to_rfc3339(),
            "include_synthetic": inc_syn,
            "alarm_aktif_menit": st.alarm_aktif_menit,
            "perangkat": perangkat,
            "penghitung": {
                "total": { "diterima": d_tot, "ditolak": t_tot, "duplikat": u_tot },
                "per_perangkat": penghitung_dev
            },
            "laju": {
                "jam_ini": { "diterima": j_d, "ditolak": j_t, "duplikat": j_u },
                "rata_per_jam_24j": { "diterima": r2(sum24_d), "ditolak": r2(sum24_t), "duplikat": r2(sum24_u) }
            },
            "laju_per_jam": laju_per_jam,
            "surat_mati": surat_mati,
            "kejadian": kejadian,
            "ota_perangkat": ota_perangkat
        })),
    ))
}

async fn get_inferensi(
    State(st): State<AppState>,
    Query(q): Query<InferensiQuery>,
) -> Result<([(header::HeaderName, &'static str); 1], Json<Value>), ApiErr> {
    let limit = q.limit.unwrap_or(200).clamp(1, 1000);
    let inc_syn = q.include_synthetic.unwrap_or(true);
    let interval_str = match q.rentang.as_deref() {
        Some("15m") => Some("15 minutes"),
        Some("1h") => Some("1 hour"),
        Some("24h") => Some("24 hours"),
        _ => None,
    };

    let rows: Vec<Value> = sqlx::query_scalar(
        r#"
        SELECT to_jsonb(t) FROM (
            SELECT
                id,
                device_id,
                msg_id,
                waktu_terima,
                ts,
                ts_sync,
                COALESCE(fw_version, '-') AS fw_version,
                mode,
                synthetic,
                di_luar_rentang,
                muatan->>'model_id' AS model_id,
                muatan->>'tugas' AS tugas,
                muatan->>'label' AS label,
                muatan->'skor' AS skor,
                CASE WHEN jsonb_typeof(muatan->'nilai') = 'number'
                     THEN (muatan->>'nilai')::double precision
                END AS nilai,
                muatan->>'nilai_satuan' AS nilai_satuan,
                muatan->'nilai_detail' AS nilai_detail,
                (muatan->>'latensi_inferensi_us')::bigint AS latensi_inferensi_us
            FROM telemetri
            WHERE topik = 'telemetry/inference'
              AND ($1::text IS NULL OR $1 = '' OR device_id = $1)
              AND ($2::boolean = true OR synthetic = false)
              AND ($3::text IS NULL OR waktu_terima >= now() - ($3::text)::interval)
            ORDER BY waktu_terima DESC, id DESC
            LIMIT $4
        ) t ORDER BY waktu_terima ASC, id ASC
        "#,
    )
    .bind(&q.device_id)
    .bind(inc_syn)
    .bind(interval_str)
    .bind(limit)
    .fetch_all(&st.pool)
    .await
    .map_err(|e| err_resp(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;

    Ok((
        [(header::CACHE_CONTROL, "no-store")],
        Json(json!({ "count": rows.len(), "rows": rows })),
    ))
}

async fn get_ota_registri(
    State(st): State<AppState>,
) -> Result<([(header::HeaderName, &'static str); 1], Json<Value>), ApiErr> {
    let firmware: Vec<Value> = sqlx::query_scalar(
        "SELECT to_jsonb(f) FROM (SELECT versi, fw_version_code, sha256, ukuran, COALESCE(catatan,'') AS catatan, diunggah FROM firmware ORDER BY diunggah DESC) f"
    )
    .fetch_all(&st.pool)
    .await
    .map_err(|e| err_resp(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;

    let kampanye: Vec<Value> = sqlx::query_scalar(
        "SELECT to_jsonb(k) FROM (SELECT id, campaign_id, versi, ukuran_potongan, jumlah_potongan, allow_downgrade, min_fw_version_code, timeout_unduh_s, timeout_self_test_s, dibuat FROM kampanye_ota ORDER BY id DESC LIMIT 30) k"
    )
    .fetch_all(&st.pool)
    .await
    .map_err(|e| err_resp(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;

    Ok((
        [(header::CACHE_CONTROL, "no-store")],
        Json(json!({
            "versi_server": VERSI_SERVER_OTA,
            "firmware": firmware,
            "kampanye": kampanye
        })),
    ))
}

async fn get_ota_registri_csv(
    State(st): State<AppState>,
) -> Result<([(header::HeaderName, &'static str); 2], String), ApiErr> {
    let csv = ekspor_registri_csv(&st)
        .await
        .map_err(|e| err_resp(StatusCode::INTERNAL_SERVER_ERROR, e))?;
    Ok((
        [
            (header::CONTENT_TYPE, "text/csv; charset=utf-8"),
            (header::CACHE_CONTROL, "no-store"),
        ],
        csv,
    ))
}

async fn post_ota_unggah(
    State(st): State<AppState>,
    Json(req): Json<UnggahOtaReq>,
) -> Result<Json<Value>, ApiErr> {
    let versi = req.versi.trim();
    if versi.is_empty()
        || versi.len() > 64
        || !versi
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_'))
    {
        return Err(err_resp(
            StatusCode::BAD_REQUEST,
            "Versi firmware hanya boleh alfanumerik, titik, strip, garis bawah",
        ));
    }
    let version_code = match req.fw_version_code {
        Some(c) if c > 0 => c,
        Some(_) => {
            return Err(err_resp(
                StatusCode::BAD_REQUEST,
                "fw_version_code harus bilangan bulat positif",
            ))
        }
        None => hitung_version_code(versi).ok_or_else(|| {
            err_resp(
                StatusCode::BAD_REQUEST,
                "fw_version_code wajib diisi bila versi tidak diawali semver X.Y.Z",
            )
        })?,
    };

    let bytes = B64
        .decode(req.data_b64.trim())
        .map_err(|_| err_resp(StatusCode::BAD_REQUEST, "Base64 biner tidak sah"))?;
    if bytes.is_empty() {
        return Err(err_resp(StatusCode::BAD_REQUEST, "Berkas biner kosong"));
    }

    let mut hasher = Sha256::new();
    hasher.update(&bytes);
    let sha_hex = hex::encode(hasher.finalize());
    let ukuran = bytes.len() as i64;
    let bin_path = st.ota_dir.join(format!("{versi}.bin"));
    std::fs::write(&bin_path, &bytes).map_err(|e| err_resp(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;

    let catatan = req.catatan.unwrap_or_default();
    sqlx::query(
        "INSERT INTO firmware(versi, fw_version_code, sha256, ukuran, catatan) VALUES($1,$2,$3,$4,$5) \
         ON CONFLICT (versi) DO UPDATE SET fw_version_code=EXCLUDED.fw_version_code, sha256=EXCLUDED.sha256, ukuran=EXCLUDED.ukuran, catatan=EXCLUDED.catatan, diunggah=now()",
    )
    .bind(versi)
    .bind(version_code)
    .bind(&sha_hex)
    .bind(ukuran)
    .bind(&catatan)
    .execute(&st.pool)
    .await
    .map_err(|e| err_resp(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;

    let _ = ekspor_registri_csv(&st).await;

    Ok(Json(json!({
        "ok": true,
        "versi": versi,
        "fw_version_code": version_code,
        "sha256": sha_hex,
        "ukuran": ukuran
    })))
}

async fn ekspor_registri_csv(st: &AppState) -> Result<String, String> {
    let rows = sqlx::query(
        r#"
        SELECT
            f.versi,
            COALESCE(f.fw_version_code, 0)::text AS fw_version_code,
            f.sha256,
            f.ukuran::text AS ukuran,
            COALESCE(f.catatan, '') AS catatan,
            to_char(f.diunggah AT TIME ZONE 'UTC', 'YYYY-MM-DD"T"HH24:MI:SS"Z"') AS diunggah,
            COALESCE(k.campaign_id, '') AS campaign_id,
            COALESCE(op.device_id, '') AS device_id,
            COALESCE(op.keadaan, '') AS keadaan_akhir,
            COALESCE(op.potongan_diterima::text, '') AS potongan_diterima,
            COALESCE(k.jumlah_potongan::text, '') AS jumlah_potongan,
            COALESCE(op.alasan_gagal, '') AS alasan_gagal,
            COALESCE(to_char(k.dibuat AT TIME ZONE 'UTC', 'YYYY-MM-DD"T"HH24:MI:SS"Z"'), '') AS kampanye_dibuat,
            COALESCE(to_char(op.diperbarui AT TIME ZONE 'UTC', 'YYYY-MM-DD"T"HH24:MI:SS"Z"'), '') AS status_diperbarui
        FROM firmware f
        LEFT JOIN kampanye_ota k ON k.versi = f.versi
        LEFT JOIN ota_perangkat op ON op.kampanye_id = k.id
        ORDER BY f.diunggah DESC, k.id DESC NULLS LAST, op.device_id ASC NULLS LAST
        "#,
    )
    .fetch_all(&st.pool)
    .await
    .map_err(|e| e.to_string())?;

    let mut csv = String::from(
        "versi,fw_version_code,sha256,ukuran,catatan,diunggah,campaign_id,device_id,keadaan_akhir,potongan_diterima,jumlah_potongan,alasan_gagal,kampanye_dibuat,status_diperbarui\n",
    );
    for r in rows {
        let g = |col: &str| -> String { r.try_get::<String, _>(col).unwrap_or_default() };
        csv.push_str(&format!(
            "{},{},{},{},{},{},{},{},{},{},{},{},{},{}\n",
            csv_quote(&g("versi")),
            g("fw_version_code"),
            csv_quote(&g("sha256")),
            g("ukuran"),
            csv_quote(&g("catatan")),
            csv_quote(&g("diunggah")),
            csv_quote(&g("campaign_id")),
            csv_quote(&g("device_id")),
            csv_quote(&g("keadaan_akhir")),
            g("potongan_diterima"),
            g("jumlah_potongan"),
            csv_quote(&g("alasan_gagal")),
            csv_quote(&g("kampanye_dibuat")),
            csv_quote(&g("status_diperbarui")),
        ));
    }
    std::fs::write(st.hasil_dir.join("registri_firmware.csv"), &csv).map_err(|e| e.to_string())?;
    Ok(csv)
}

async fn ambil_status_ota(pool: &PgPool, kampanye_id: i64) -> HashMap<String, String> {
    let rows = sqlx::query("SELECT device_id, keadaan FROM ota_perangkat WHERE kampanye_id=$1")
        .bind(kampanye_id)
        .fetch_all(pool)
        .await
        .unwrap_or_default();
    let mut map = HashMap::new();
    for r in rows {
        if let (Ok(d), Ok(k)) = (r.try_get::<String, _>("device_id"), r.try_get::<String, _>("keadaan")) {
            map.insert(d, k);
        }
    }
    map
}

fn sudah_terminal(keadaan: Option<&String>) -> bool {
    matches!(
        keadaan.map(|s| s.as_str()),
        Some("CONFIRMED" | "FAILED" | "ROLLED_BACK")
    )
}

fn sudah_lewat_unduh(keadaan: Option<&String>) -> bool {
    matches!(
        keadaan.map(|s| s.as_str()),
        Some(
            "VERIFYING"
                | "READY_TO_BOOT"
                | "REBOOTING"
                | "SELF_TEST"
                | "CONFIRMED"
                | "FAILED"
                | "ROLLED_BACK"
        )
    )
}

async fn perangkat_online(pool: &PgPool, dev: &str) -> bool {
    sqlx::query_scalar::<_, bool>(
        "SELECT COALESCE(keadaan, '') = 'online' FROM perangkat WHERE device_id = $1",
    )
    .bind(dev)
    .fetch_optional(pool)
    .await
    .ok()
    .flatten()
    .unwrap_or(true)
}

async fn tunggu_perangkat_online(
    pool: &PgPool,
    dev: &str,
    maks_detik: u64,
    deadline: Instant,
) -> bool {
    if perangkat_online(pool, dev).await {
        return true;
    }
    for _ in 0..maks_detik {
        if Instant::now() >= deadline {
            return false;
        }
        sleep(Duration::from_secs(1)).await;
        if perangkat_online(pool, dev).await {
            return true;
        }
    }
    perangkat_online(pool, dev).await
}

async fn tunggu_antrean_reda(
    pool: &PgPool,
    kampanye_id: i64,
    dev: &str,
    diam_detik: u64,
    maks_detik: u64,
    deadline: Instant,
) {
    let mulai = Instant::now();
    let mut last_rx: i32 = -1;
    let mut last_change = Instant::now();
    loop {
        if Instant::now() >= deadline || mulai.elapsed() >= Duration::from_secs(maks_detik) {
            break;
        }
        let row = sqlx::query_as::<_, (String, i32)>(
            "SELECT keadaan, potongan_diterima FROM ota_perangkat WHERE kampanye_id=$1 AND device_id=$2",
        )
        .bind(kampanye_id)
        .bind(dev)
        .fetch_optional(pool)
        .await
        .ok()
        .flatten();
        match row {
            Some((st, rx)) if st == "DOWNLOADING" => {
                if rx > last_rx {
                    last_rx = rx;
                    last_change = Instant::now();
                } else if last_change.elapsed() >= Duration::from_secs(diam_detik) {
                    break;
                }
            }
            _ => break,
        }
        sleep(Duration::from_secs(3)).await;
    }
}

struct InfoOffer<'a> {
    tenant: &'a str,
    cid: &'a str,
    ts_now: &'a str,
    versi: &'a str,
    fw_version_code: i32,
    sha256: &'a str,
    ukuran: i64,
    ukuran_potongan: usize,
    jumlah_potongan: i32,
    min_fw_version_code: i32,
    allow_downgrade: bool,
    timeout_unduh_s: i32,
    timeout_self_test_s: i32,
    catatan: &'a str,
    kampanye_id: i64,
}

async fn kirim_ota_offer(client: &AsyncClient, info: &InfoOffer<'_>, dev: &str) {
    let manifes = json!({
        "schema_version": "1.0",
        "campaign_id": info.cid,
        "device_id": dev,
        "ts": info.ts_now,
        "fw_version": info.versi,
        "fw_version_code": info.fw_version_code,
        "fw_sha256": info.sha256,
        "fw_size_byte": info.ukuran,
        "chunk_size_byte": info.ukuran_potongan,
        "chunk_count": info.jumlah_potongan,
        "chunk_encoding": "base64",
        "min_fw_version_code": info.min_fw_version_code,
        "allow_downgrade": info.allow_downgrade,
        "timeout_unduh_s": info.timeout_unduh_s,
        "timeout_self_test_s": info.timeout_self_test_s,
        "catatan": info.catatan,
    });
    let topik_offer = format!("iot5/{}/{}/ota/offer", info.tenant, dev);
    if let Err(e) = client
        .publish(topik_offer, QoS::AtLeastOnce, false, manifes.to_string())
        .await
    {
        eprintln!(
            "dasbor-ota-{}: gagal terbit ota/offer ke {dev}: {e}",
            info.kampanye_id
        );
    }
}

async fn kirim_satu_potongan(
    client: &AsyncClient,
    tenant: &str,
    cid: &str,
    dev: &str,
    seq: usize,
    total: i32,
    chunk: &[u8],
    kampanye_id: i64,
) {
    let mut h = Sha256::new();
    h.update(chunk);
    let c_sha = hex::encode(h.finalize());
    let c_b64 = B64.encode(chunk);
    let muatan = json!({
        "schema_version": "1.0",
        "campaign_id": cid,
        "device_id": dev,
        "seq": seq,
        "total": total,
        "data": c_b64,
        "chunk_sha256": c_sha,
    });
    let topik_chunk = format!("iot5/{tenant}/{dev}/ota/chunk");
    if let Err(e) = client
        .publish(topik_chunk, QoS::AtLeastOnce, false, muatan.to_string())
        .await
    {
        eprintln!("dasbor-ota-{kampanye_id}: gagal terbit chunk seq={seq} ke {dev}: {e}");
    }
}

// ---------------------------------------------------------------------------
// Flow control OTA berbasis ACK (jendela geser per perangkat)
//
// Peladen tidak lagi menembakkan seluruh potongan sekaligus. Untuk tiap perangkat,
// paling banyak `jendela` potongan boleh "di udara" (terkirim tetapi belum dikonfirmasi
// `ota/ack`). Potongan baru hanya diterbitkan setelah ada ACK, sehingga antrean MQTT/TCP
// pada papan lambat (mis. g00-b02) tidak pernah meluap. ACK dibaca langsung dari broker
// (berlangganan `ota/ack`) dengan cadangan pembacaan tabel `ota_potongan_ack`.
// ---------------------------------------------------------------------------

const VERSI_SERVER_OTA: &str = "ota-ack-window-v6";
const JENDELA_DEFAULT: u8 = 4;
const JENDELA_MAKS: u8 = 16;
const RTO_AWAL: Duration = Duration::from_millis(4000);
const RTO_MIN: Duration = Duration::from_millis(1200);
const RTO_MAKS: Duration = Duration::from_secs(12);
/// Hentikan pengiriman ke perangkat yang tidak menambah ACK sama sekali selama ini.
const MACET_DETIK: u64 = 90;
/// Bila tidak ada ACK via MQTT selama ini, baca ACK dari basis data (jalur ingestion).
const CADANGAN_DB: Duration = Duration::from_millis(1500);

#[derive(Debug, Clone, Copy)]
struct AckPotongan {
    seq: usize,
    ok: bool,
}

/// Mengurai pesan `iot5/{tenant}/{dev}/ota/ack` milik kampanye `cid`.
fn urai_ack(topik: &str, muatan: &[u8], tenant: &str, cid: &str) -> Option<(String, AckPotongan)> {
    let bagian: Vec<&str> = topik.split('/').collect();
    if bagian.len() != 5
        || bagian[0] != "iot5"
        || bagian[1] != tenant
        || bagian[3] != "ota"
        || bagian[4] != "ack"
    {
        return None;
    }
    let v: Value = serde_json::from_slice(muatan).ok()?;
    if v.get("campaign_id").and_then(|x| x.as_str()) != Some(cid) {
        return None;
    }
    let seq = v.get("seq").and_then(|x| x.as_i64())?;
    if seq < 0 {
        return None;
    }
    let diterima = v.get("diterima").and_then(|x| x.as_bool()).unwrap_or(false);
    let hash_ok = v.get("chunk_hash_cocok").and_then(|x| x.as_bool()).unwrap_or(false);
    Some((
        bagian[2].to_string(),
        AckPotongan {
            seq: seq as usize,
            ok: diterima && hash_ok,
        },
    ))
}

/// Penaksir waktu bolak-balik (Jacobson/Karels) untuk batas waktu ACK adaptif.
struct PenaksirRtt {
    srtt: Option<f64>,
    rttvar: f64,
    rto: Duration,
}

impl PenaksirRtt {
    fn baru() -> Self {
        Self {
            srtt: None,
            rttvar: 0.0,
            rto: RTO_AWAL,
        }
    }

    fn sampel(&mut self, r: Duration) {
        let r = r.as_secs_f64();
        let s = match self.srtt {
            None => {
                self.rttvar = r / 2.0;
                r
            }
            Some(s) => {
                self.rttvar = 0.75 * self.rttvar + 0.25 * (s - r).abs();
                0.875 * s + 0.125 * r
            }
        };
        self.srtt = Some(s);
        let rto = s + (4.0 * self.rttvar).max(0.2);
        self.rto = Duration::from_secs_f64(rto).clamp(RTO_MIN, RTO_MAKS);
    }

    fn mundur(&mut self) {
        self.rto = (self.rto * 2).min(RTO_MAKS);
    }
}

struct KonteksJendela {
    client: AsyncClient,
    pool: PgPool,
    tenant: String,
    cid: String,
    kampanye_id: i64,
    bytes: Arc<Vec<u8>>,
    ukuran_potongan: usize,
    jumlah_potongan: i32,
    jendela: usize,
    jeda_ms: u64,
    deadline: Instant,
}

impl KonteksJendela {
    fn potongan(&self, idx: usize) -> &[u8] {
        let awal = idx * self.ukuran_potongan;
        let akhir = (awal + self.ukuran_potongan).min(self.bytes.len());
        &self.bytes[awal..akhir]
    }
}

#[derive(Debug)]
#[allow(dead_code)] // isi varian dibaca lewat format Debug pada log
enum HasilJendela {
    Lengkap,
    LewatUnduh(String),
    Macet,
    BatasWaktu,
    SaluranPutus,
}

/// Status jendela satu perangkat.
struct StatusJendela {
    diakui: Vec<bool>,
    coba: Vec<u32>,
    sisa: usize,
    di_udara: HashMap<usize, Instant>,
    antre_ulang: VecDeque<usize>,
    berikut: usize,
    cwnd: usize,
    jendela_maks: usize,
    ack_sejak_naik: usize,
    rtt: PenaksirRtt,
    maju_terakhir: Instant,
}

impl StatusJendela {
    fn baru(n: usize, jendela: usize) -> Self {
        Self {
            diakui: vec![false; n],
            coba: vec![0; n],
            sisa: n,
            di_udara: HashMap::new(),
            antre_ulang: VecDeque::new(),
            berikut: 0,
            cwnd: jendela,
            jendela_maks: jendela,
            ack_sejak_naik: 0,
            rtt: PenaksirRtt::baru(),
            maju_terakhir: Instant::now(),
        }
    }

    /// Potongan berikut yang perlu dikirim: kiriman ulang didahulukan.
    fn ambil_berikut(&mut self) -> Option<usize> {
        while let Some(i) = self.antre_ulang.pop_front() {
            if !self.diakui[i] && !self.di_udara.contains_key(&i) {
                return Some(i);
            }
        }
        let n = self.diakui.len();
        while self.berikut < n
            && (self.diakui[self.berikut] || self.di_udara.contains_key(&self.berikut))
        {
            self.berikut += 1;
        }
        if self.berikut < n {
            self.berikut += 1;
            Some(self.berikut - 1)
        } else {
            None
        }
    }

    /// Catat ACK positif. `ukur_rtt` = boleh dipakai sebagai sampel RTT (jalur MQTT langsung).
    fn akui(&mut self, seq: usize, sekarang: Instant, ukur_rtt: bool) {
        if seq >= self.diakui.len() {
            return;
        }
        if let Some(t) = self.di_udara.remove(&seq) {
            // Algoritma Karn: hanya potongan yang terkirim sekali yang menjadi sampel RTT
            if ukur_rtt && self.coba[seq] == 1 {
                self.rtt.sampel(sekarang.saturating_duration_since(t));
            }
        }
        if !self.diakui[seq] {
            self.diakui[seq] = true;
            self.sisa -= 1;
            self.maju_terakhir = sekarang;
            self.ack_sejak_naik += 1;
            if self.ack_sejak_naik >= self.cwnd {
                self.cwnd = (self.cwnd + 1).min(self.jendela_maks);
                self.ack_sejak_naik = 0;
            }
        }
    }

    /// ACK negatif (gagal tulis / hash tidak cocok): kirim ulang secepatnya.
    fn tolak(&mut self, seq: usize) {
        if seq >= self.diakui.len() || self.diakui[seq] {
            return;
        }
        self.di_udara.remove(&seq);
        self.antre_ulang.push_front(seq);
    }

    fn jumlah_diakui(&self) -> usize {
        self.diakui.len() - self.sisa
    }
}

async fn keadaan_ota_perangkat(pool: &PgPool, kampanye_id: i64, dev: &str) -> Option<String> {
    sqlx::query_scalar::<_, String>(
        "SELECT keadaan FROM ota_perangkat WHERE kampanye_id=$1 AND device_id=$2",
    )
    .bind(kampanye_id)
    .bind(dev)
    .fetch_optional(pool)
    .await
    .ok()
    .flatten()
}

/// Mengirim seluruh potongan ke satu perangkat dengan jendela geser berbasis ACK.
async fn kirim_berjendela(
    ctx: Arc<KonteksJendela>,
    dev: String,
    mut rx: mpsc::UnboundedReceiver<AckPotongan>,
) -> HasilJendela {
    let kid = ctx.kampanye_id;
    let n = ctx.jumlah_potongan.max(0) as usize;
    let mut s = StatusJendela::baru(n, ctx.jendela.max(1));
    let mut ack_mqtt_terakhir = Instant::now();
    let mut cek_db_terakhir = Instant::now();
    let mut kirim_ulang_total: u64 = 0;
    let mut kedaluwarsa_total: u64 = 0;
    let mut log_berikut = 100usize;
    let mulai = Instant::now();

    let hasil = loop {
        if s.sisa == 0 {
            break HasilJendela::Lengkap;
        }
        if Instant::now() >= ctx.deadline {
            break HasilJendela::BatasWaktu;
        }
        if s.maju_terakhir.elapsed() >= Duration::from_secs(MACET_DETIK) {
            break HasilJendela::Macet;
        }

        // 1. Isi jendela hingga cwnd potongan di udara
        while s.di_udara.len() < s.cwnd && Instant::now() < ctx.deadline {
            let Some(idx) = s.ambil_berikut() else { break };
            if s.coba[idx] > 0 {
                kirim_ulang_total += 1;
            }
            s.coba[idx] += 1;
            kirim_satu_potongan(
                &ctx.client,
                &ctx.tenant,
                &ctx.cid,
                &dev,
                idx,
                ctx.jumlah_potongan,
                ctx.potongan(idx),
                kid,
            )
            .await;
            s.di_udara.insert(idx, Instant::now());
            if ctx.jeda_ms > 0 {
                sleep(Duration::from_millis(ctx.jeda_ms)).await;
            }
        }

        // 2. Tunggu ACK, kedaluwarsa potongan tertua, atau detak 1 detik
        let sekarang = Instant::now();
        let batas_rto = s
            .di_udara
            .values()
            .min()
            .map(|t| *t + s.rtt.rto)
            .unwrap_or(sekarang + Duration::from_secs(1));
        let batas = batas_rto
            .min(sekarang + Duration::from_secs(1))
            .min(ctx.deadline);
        let mut masuk: Vec<AckPotongan> = Vec::new();
        tokio::select! {
            m = rx.recv() => match m {
                Some(a) => masuk.push(a),
                None => break HasilJendela::SaluranPutus,
            },
            _ = sleep_until(batas) => {}
        }
        while let Ok(a) = rx.try_recv() {
            masuk.push(a);
        }
        let sekarang = Instant::now();
        if !masuk.is_empty() {
            ack_mqtt_terakhir = sekarang;
        }
        for a in masuk {
            if a.ok {
                s.akui(a.seq, sekarang, true);
            } else {
                s.tolak(a.seq);
            }
        }

        // 3. Cadangan: ACK yang hanya sampai lewat ingestion -> basis data
        if !s.di_udara.is_empty()
            && ack_mqtt_terakhir.elapsed() >= CADANGAN_DB
            && cek_db_terakhir.elapsed() >= CADANGAN_DB
        {
            cek_db_terakhir = Instant::now();
            let rows = sqlx::query_scalar::<_, i32>(
                "SELECT seq FROM ota_potongan_ack WHERE kampanye_id=$1 AND device_id=$2 AND diterima AND chunk_hash_cocok",
            )
            .bind(kid)
            .bind(&dev)
            .fetch_all(&ctx.pool)
            .await
            .unwrap_or_default();
            let t = Instant::now();
            for seq in rows {
                if seq >= 0 {
                    s.akui(seq as usize, t, false);
                }
            }
        }

        if s.jumlah_diakui() >= log_berikut {
            eprintln!(
                "dasbor-ota-{kid}: {dev} {}/{n} potongan terkonfirmasi (cwnd={}, rto={}ms, kirim_ulang={kirim_ulang_total})",
                s.jumlah_diakui(),
                s.cwnd,
                s.rtt.rto.as_millis()
            );
            while log_berikut <= s.jumlah_diakui() {
                log_berikut += 100;
            }
        }

        // 4. Potongan yang melewati batas waktu ACK dianggap hilang
        let sekarang = Instant::now();
        let mut kedaluwarsa: Vec<usize> = s
            .di_udara
            .iter()
            .filter(|(_, t)| sekarang >= **t + s.rtt.rto)
            .map(|(i, _)| *i)
            .collect();
        if !kedaluwarsa.is_empty() {
            kedaluwarsa.sort_unstable();
            kedaluwarsa_total += kedaluwarsa.len() as u64;
            // Tanda kemacetan: kecilkan jendela (multiplicative decrease) & mundurkan RTO
            s.cwnd = (s.cwnd / 2).max(1);
            s.ack_sejak_naik = 0;
            s.rtt.mundur();

            let keadaan = keadaan_ota_perangkat(&ctx.pool, kid, &dev).await;
            if sudah_lewat_unduh(keadaan.as_ref()) {
                break HasilJendela::LewatUnduh(keadaan.unwrap_or_default());
            }
            if !perangkat_online(&ctx.pool, &dev).await {
                eprintln!("dasbor-ota-{kid}: {dev} luring saat unduhan, jeda kirim hingga daring kembali");
                let _ = tunggu_perangkat_online(&ctx.pool, &dev, 30, ctx.deadline).await;
            }
            eprintln!(
                "dasbor-ota-{kid}: {dev} {} potongan tanpa ACK (mis. seq={}), kirim ulang dengan cwnd={} rto={}ms",
                kedaluwarsa.len(),
                kedaluwarsa[0],
                s.cwnd,
                s.rtt.rto.as_millis()
            );
            for i in kedaluwarsa {
                s.di_udara.remove(&i);
                s.antre_ulang.push_back(i);
            }
        }
    };

    eprintln!(
        "dasbor-ota-{kid}: {dev} selesai kirim berjendela: {hasil:?}, {}/{n} terkonfirmasi, kirim_ulang={kirim_ulang_total}, kedaluwarsa={kedaluwarsa_total}, durasi={:.1}s",
        s.jumlah_diakui(),
        mulai.elapsed().as_secs_f64()
    );
    hasil
}

async fn post_ota_kampanye(
    State(st): State<AppState>,
    Json(req): Json<KampanyeOtaReq>,
) -> Result<Json<Value>, ApiErr> {
    let mut dilihat = HashSet::new();
    let mut devs = Vec::new();
    for raw in &req.device_ids {
        let d = raw.trim();
        if !id_sah(d) {
            return Err(err_resp(
                StatusCode::BAD_REQUEST,
                format!("device_id tidak sah: '{d}' (wajib huruf kecil, angka, tanda hubung, 1..64)"),
            ));
        }
        if dilihat.insert(d.to_string()) {
            devs.push(d.to_string());
        }
    }
    if devs.is_empty() {
        return Err(err_resp(StatusCode::BAD_REQUEST, "Pilih minimal 1 perangkat sasaran"));
    }

    let fw_row = sqlx::query(
        "SELECT COALESCE(fw_version_code, 0) AS fw_version_code, sha256, ukuran, COALESCE(catatan,'') AS catatan FROM firmware WHERE versi=$1",
    )
    .bind(&req.versi)
    .fetch_optional(&st.pool)
    .await
    .map_err(|e| err_resp(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?
    .ok_or_else(|| err_resp(StatusCode::NOT_FOUND, "Versi firmware belum terdaftar"))?;

    let mut fw_version_code: i32 = fw_row.try_get("fw_version_code").unwrap_or(0);
    if fw_version_code <= 0 {
        fw_version_code = hitung_version_code(&req.versi).unwrap_or(0);
    }
    let sha256: String = fw_row.try_get("sha256").unwrap_or_default();
    let ukuran: i64 = fw_row.try_get("ukuran").unwrap_or(0);
    let catatan: String = fw_row.try_get("catatan").unwrap_or_default();
    let bin_path = st.ota_dir.join(format!("{}.bin", req.versi));
    let bytes = std::fs::read(&bin_path)
        .map_err(|_| err_resp(StatusCode::NOT_FOUND, "Berkas .bin tidak ditemukan di server"))?;

    let ukuran_potongan = req.ukuran_potongan.unwrap_or(1024).clamp(128, 4096) as usize;
    let jumlah_potongan = bytes.chunks(ukuran_potongan).len() as i32;
    let jeda_ms = req.jeda_ms.unwrap_or(25).clamp(5, 500);
    let allow_downgrade = req.allow_downgrade.unwrap_or(false);
    let min_fw_version_code = req.min_fw_version_code.unwrap_or(0).max(0);
    let timeout_unduh_s = req.timeout_unduh_s.unwrap_or(900).clamp(30, 3600);
    let timeout_self_test_s = req.timeout_self_test_s.unwrap_or(120).clamp(10, 1800);
    let tunggu_siap_detik = req.tunggu_siap_detik.unwrap_or(25).min(60);
    let kirim_ulang_maks = req.kirim_ulang_maks.unwrap_or(12).min(25);
    let jendela_ack = req.jendela_ack.unwrap_or(JENDELA_DEFAULT).min(JENDELA_MAKS) as usize;

    let kampanye_id: i64 = sqlx::query_scalar(
        "INSERT INTO kampanye_ota(versi, ukuran_potongan, jumlah_potongan, allow_downgrade, min_fw_version_code, timeout_unduh_s, timeout_self_test_s) \
         VALUES($1,$2,$3,$4,$5,$6,$7) RETURNING id",
    )
    .bind(&req.versi)
    .bind(ukuran_potongan as i32)
    .bind(jumlah_potongan)
    .bind(allow_downgrade)
    .bind(min_fw_version_code)
    .bind(timeout_unduh_s)
    .bind(timeout_self_test_s)
    .fetch_one(&st.pool)
    .await
    .map_err(|e| err_resp(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;

    let campaign_id = format!("ota-{kampanye_id:06}");
    sqlx::query("UPDATE kampanye_ota SET campaign_id=$1 WHERE id=$2")
        .bind(&campaign_id)
        .bind(kampanye_id)
        .execute(&st.pool)
        .await
        .map_err(|e| err_resp(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;

    for dev in &devs {
        sqlx::query(
            "INSERT INTO ota_perangkat(kampanye_id, device_id, keadaan, potongan_diterima, state_diperbarui, diperbarui) \
             VALUES($1,$2,'OFFERED',0,now(),now())",
        )
        .bind(kampanye_id)
        .bind(dev)
        .execute(&st.pool)
        .await
        .map_err(|e| err_resp(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;

        sqlx::query(
            "INSERT INTO riwayat_ota_status(kampanye_id, device_id, state, alasan) VALUES($1,$2,'OFFERED',NULL)",
        )
        .bind(kampanye_id)
        .bind(dev)
        .execute(&st.pool)
        .await
        .map_err(|e| err_resp(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;
    }

    let _ = ekspor_registri_csv(&st).await;

    // Terbitkan offer + potongan di tugas latar belakang agar HTTP merespons cepat
    let st_bg = st.clone();
    let versi = req.versi.clone();
    let devs_bg = devs.clone();
    let cid_bg = campaign_id.clone();
    tokio::spawn(async move {
        let mut opts = MqttOptions::new(
            format!("dasbor-ota-{kampanye_id}"),
            &st_bg.mqtt_host,
            st_bg.mqtt_port,
        );
        opts.set_keep_alive(Duration::from_secs(30))
            .set_max_packet_size(64 * 1024, 64 * 1024)
            .set_inflight(50);
        if !st_bg.mqtt_user.is_empty() {
            opts.set_credentials(&st_bg.mqtt_user, &st_bg.mqtt_pass);
        }
        let (client, mut eventloop) = AsyncClient::new(opts, 64);
        let selesai = Arc::new(AtomicBool::new(false));
        let selesai_ev = Arc::clone(&selesai);

        // Saluran ACK per perangkat (hanya untuk mode jendela)
        let mut pengirim_ack: HashMap<String, mpsc::UnboundedSender<AckPotongan>> = HashMap::new();
        let mut penerima_ack: HashMap<String, mpsc::UnboundedReceiver<AckPotongan>> = HashMap::new();
        if jendela_ack > 0 {
            for dev in &devs_bg {
                let (tx, rx) = mpsc::unbounded_channel();
                pengirim_ack.insert(dev.clone(), tx);
                penerima_ack.insert(dev.clone(), rx);
            }
        }
        let tenant_ev = st_bg.tenant.clone();
        let cid_ev = cid_bg.clone();

        tokio::spawn(async move {
            let mut err_cnt = 0u8;
            while !selesai_ev.load(Ordering::Relaxed) {
                match eventloop.poll().await {
                    Ok(Event::Incoming(Packet::Publish(p))) => {
                        err_cnt = 0;
                        if let Some((dev, ack)) = urai_ack(&p.topic, &p.payload, &tenant_ev, &cid_ev) {
                            if let Some(tx) = pengirim_ack.get(&dev) {
                                let _ = tx.send(ack);
                            }
                        }
                    }
                    Ok(Event::Incoming(Packet::SubAck(s))) => {
                        err_cnt = 0;
                        if s
                            .return_codes
                            .iter()
                            .any(|c| matches!(c, SubscribeReasonCode::Failure))
                        {
                            eprintln!("dasbor-ota-{kampanye_id}: langganan ota/ack ditolak broker, ACK dibaca dari basis data");
                        }
                    }
                    Ok(_) => err_cnt = 0,
                    Err(e) => {
                        err_cnt += 1;
                        eprintln!("dasbor-ota-{kampanye_id}: mqtt err ({err_cnt}/15): {e}");
                        if err_cnt >= 15 {
                            break;
                        }
                        sleep(Duration::from_millis(500)).await;
                    }
                }
            }
        });

        if jendela_ack > 0 {
            for dev in &devs_bg {
                let topik_ack = format!("iot5/{}/{}/ota/ack", st_bg.tenant, dev);
                if let Err(e) = client.subscribe(topik_ack, QoS::AtLeastOnce).await {
                    eprintln!("dasbor-ota-{kampanye_id}: gagal berlangganan ota/ack {dev}: {e}");
                }
            }
        }

        sleep(Duration::from_millis(800)).await;

        let deadline = Instant::now()
            + Duration::from_secs((timeout_unduh_s as u64).saturating_sub(15).max(90));
        let ts_now = chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Secs, true);
        let offer_info = InfoOffer {
            tenant: &st_bg.tenant,
            cid: &cid_bg,
            ts_now: &ts_now,
            versi: &versi,
            fw_version_code,
            sha256: &sha256,
            ukuran,
            ukuran_potongan,
            jumlah_potongan,
            min_fw_version_code,
            allow_downgrade,
            timeout_unduh_s,
            timeout_self_test_s,
            catatan: &catatan,
            kampanye_id,
        };
        for dev in &devs_bg {
            if tunggu_siap_detik > 0 {
                let _ = tunggu_perangkat_online(&st_bg.pool, dev, 15, deadline).await;
            }
            kirim_ota_offer(&client, &offer_info, dev).await;
        }

        // Tunggu perangkat menyelesaikan hapus partisi Flash hingga melaporkan DOWNLOADING
        if tunggu_siap_detik > 0 {
            let maks_poll = tunggu_siap_detik * 2;
            for step in 0..maks_poll {
                sleep(Duration::from_millis(500)).await;
                let st_map = ambil_status_ota(&st_bg.pool, kampanye_id).await;
                if devs_bg.iter().all(|d| sudah_terminal(st_map.get(d))) {
                    eprintln!("dasbor-ota-{kampanye_id}: semua perangkat terminal sebelum kirim chunk");
                    sleep(Duration::from_millis(500)).await;
                    let _ = client.disconnect().await;
                    selesai.store(true, Ordering::Relaxed);
                    return;
                }
                if devs_bg
                    .iter()
                    .any(|d| st_map.get(d).map(|s| s.as_str()) == Some("DOWNLOADING"))
                {
                    sleep(Duration::from_millis(1000)).await;
                    break;
                }
                if step > 0 && step % 10 == 0 {
                    for dev in &devs_bg {
                        if st_map.get(dev).map(|s| s.as_str()) == Some("OFFERED")
                            && perangkat_online(&st_bg.pool, dev).await
                        {
                            eprintln!("dasbor-ota-{kampanye_id}: kirim ulang ota/offer ke {dev} (masih OFFERED)");
                            kirim_ota_offer(&client, &offer_info, dev).await;
                        }
                    }
                }
            }
        } else {
            sleep(Duration::from_millis(120)).await;
        }

        let mut st_map = ambil_status_ota(&st_bg.pool, kampanye_id).await;
        if tunggu_siap_detik > 0
            && !devs_bg
                .iter()
                .any(|d| st_map.get(d).map(|s| s.as_str()) == Some("DOWNLOADING"))
        {
            eprintln!("dasbor-ota-{kampanye_id}: tidak ada perangkat DOWNLOADING, batalkan kirim chunk");
            sleep(Duration::from_millis(500)).await;
            let _ = client.disconnect().await;
            selesai.store(true, Ordering::Relaxed);
            return;
        }
        if jendela_ack > 0 && !devs_bg.iter().all(|d| sudah_lewat_unduh(st_map.get(d))) {
            // Mode flow control: tiap perangkat punya jendela ACK sendiri dan berjalan paralel
            eprintln!(
                "dasbor-ota-{kampanye_id}: kirim {jumlah_potongan} potongan dengan jendela ACK={jendela_ack}, jeda={jeda_ms}ms"
            );
            let ctx = Arc::new(KonteksJendela {
                client: client.clone(),
                pool: st_bg.pool.clone(),
                tenant: st_bg.tenant.clone(),
                cid: cid_bg.clone(),
                kampanye_id,
                bytes: Arc::new(bytes),
                ukuran_potongan,
                jumlah_potongan,
                jendela: jendela_ack,
                jeda_ms,
                deadline,
            });
            let mut tugas = tokio::task::JoinSet::new();
            for dev in &devs_bg {
                if sudah_lewat_unduh(st_map.get(dev)) {
                    continue;
                }
                if let Some(rx) = penerima_ack.remove(dev) {
                    let ctx = Arc::clone(&ctx);
                    let dev = dev.clone();
                    tugas.spawn(async move { kirim_berjendela(ctx, dev, rx).await });
                }
            }
            while let Some(r) = tugas.join_next().await {
                if let Err(e) = r {
                    eprintln!("dasbor-ota-{kampanye_id}: tugas kirim berjendela gagal: {e}");
                }
            }
        } else if !devs_bg.iter().all(|d| sudah_lewat_unduh(st_map.get(d))) {
            let chunks: Vec<&[u8]> = bytes.chunks(ukuran_potongan).collect();
            for (idx, chunk) in chunks.iter().enumerate() {
                if idx > 0 && idx % 16 == 0 {
                    if Instant::now() >= deadline {
                        break;
                    }
                    st_map = ambil_status_ota(&st_bg.pool, kampanye_id).await;
                    if devs_bg.iter().all(|d| sudah_lewat_unduh(st_map.get(d))) {
                        break;
                    }
                    let mut ada_online = false;
                    for d in &devs_bg {
                        if !sudah_lewat_unduh(st_map.get(d))
                            && perangkat_online(&st_bg.pool, d).await
                        {
                            ada_online = true;
                            break;
                        }
                    }
                    if !ada_online {
                        for _ in 0..25 {
                            if Instant::now() >= deadline {
                                break;
                            }
                            sleep(Duration::from_secs(1)).await;
                            let mut ok = false;
                            for d in &devs_bg {
                                if !sudah_lewat_unduh(st_map.get(d))
                                    && perangkat_online(&st_bg.pool, d).await
                                {
                                    ok = true;
                                    break;
                                }
                            }
                            if ok {
                                break;
                            }
                        }
                    }
                }
                if Instant::now() >= deadline {
                    break;
                }
                for dev in &devs_bg {
                    if !sudah_lewat_unduh(st_map.get(dev)) {
                        kirim_satu_potongan(
                            &client,
                            &st_bg.tenant,
                            &cid_bg,
                            dev,
                            idx,
                            jumlah_potongan,
                            chunk,
                            kampanye_id,
                        )
                        .await;
                    }
                }
                sleep(Duration::from_millis(jeda_ms)).await;
            }

            if kirim_ulang_maks > 0 {
                for ronde in 1..=kirim_ulang_maks {
                    sleep(Duration::from_millis(3000)).await;
                    if Instant::now() >= deadline {
                        break;
                    }
                    let st_now = ambil_status_ota(&st_bg.pool, kampanye_id).await;
                    let aktif: Vec<&String> = devs_bg
                        .iter()
                        .filter(|d| st_now.get(*d).map(|s| s.as_str()) == Some("DOWNLOADING"))
                        .collect();
                    if aktif.is_empty() {
                        break;
                    }
                    let mut ada_kirim = false;
                    for dev in aktif {
                        if Instant::now() >= deadline {
                            break;
                        }
                        tunggu_antrean_reda(&st_bg.pool, kampanye_id, dev, 9, 90, deadline).await;
                        let st_setelah = ambil_status_ota(&st_bg.pool, kampanye_id).await;
                        if st_setelah.get(dev).map(|s| s.as_str()) != Some("DOWNLOADING") {
                            continue;
                        }
                        let _ = tunggu_perangkat_online(&st_bg.pool, dev, 30, deadline).await;
                        let ack_rows = sqlx::query_scalar::<_, i32>(
                            "SELECT seq FROM ota_potongan_ack WHERE kampanye_id=$1 AND device_id=$2 AND diterima=true AND chunk_hash_cocok=true",
                        )
                        .bind(kampanye_id)
                        .bind(dev)
                        .fetch_all(&st_bg.pool)
                        .await
                        .unwrap_or_default();
                        let acked: HashSet<i32> = ack_rows.into_iter().collect();
                        if ronde > 1 && acked.is_empty() {
                            continue;
                        }
                        let hilang: Vec<usize> = (0..chunks.len())
                            .filter(|idx| !acked.contains(&(*idx as i32)))
                            .collect();
                        if hilang.is_empty() {
                            continue;
                        }
                        ada_kirim = true;
                        let jeda_ronde = if hilang.len() <= 50 {
                            jeda_ms.max(150)
                        } else {
                            jeda_ms.max(80)
                        };
                        eprintln!(
                            "dasbor-ota-{kampanye_id}: kirim ulang {} potongan ke {dev} (ronde {ronde}, jeda={jeda_ronde}ms)",
                            hilang.len()
                        );
                        for (k, idx) in hilang.into_iter().enumerate() {
                            if k > 0 && k % 16 == 0 {
                                if Instant::now() >= deadline {
                                    break;
                                }
                                let st_cek = ambil_status_ota(&st_bg.pool, kampanye_id).await;
                                if st_cek.get(dev).map(|s| s.as_str()) != Some("DOWNLOADING") {
                                    break;
                                }
                                if !perangkat_online(&st_bg.pool, dev).await {
                                    let _ = tunggu_perangkat_online(&st_bg.pool, dev, 30, deadline).await;
                                }
                            }
                            if Instant::now() >= deadline {
                                break;
                            }
                            kirim_satu_potongan(
                                &client,
                                &st_bg.tenant,
                                &cid_bg,
                                dev,
                                idx,
                                jumlah_potongan,
                                chunks[idx],
                                kampanye_id,
                            )
                            .await;
                            sleep(Duration::from_millis(jeda_ronde)).await;
                        }
                    }
                    if !ada_kirim || Instant::now() >= deadline {
                        break;
                    }
                }
            }
        }

        sleep(Duration::from_millis(800)).await;
        let _ = client.disconnect().await;
        selesai.store(true, Ordering::Relaxed);
    });

    Ok(Json(json!({
        "ok": true,
        "kampanye_id": kampanye_id,
        "campaign_id": campaign_id,
        "versi": req.versi,
        "jumlah_potongan": jumlah_potongan,
        "jendela_ack": jendela_ack
    })))
}

#[cfg(test)]
mod uji {
    use super::*;
    use sqlx::postgres::PgPoolOptions;
    use std::sync::{atomic::AtomicUsize, Mutex};

    #[test]
    fn urai_ack_menyaring_topik_dan_kampanye() {
        let ok = br#"{"campaign_id":"ota-000001","seq":7,"diterima":true,"chunk_hash_cocok":true}"#;
        let (dev, a) = urai_ack("iot5/uji/g00-b02/ota/ack", ok, "uji", "ota-000001").unwrap();
        assert_eq!(dev, "g00-b02");
        assert_eq!(a.seq, 7);
        assert!(a.ok);

        let nak = br#"{"campaign_id":"ota-000001","seq":3,"diterima":true,"chunk_hash_cocok":false}"#;
        assert!(!urai_ack("iot5/uji/g00-b02/ota/ack", nak, "uji", "ota-000001").unwrap().1.ok);

        assert!(urai_ack("iot5/uji/g00-b02/ota/ack", ok, "uji", "ota-000002").is_none());
        assert!(urai_ack("iot5/lain/g00-b02/ota/ack", ok, "uji", "ota-000001").is_none());
        assert!(urai_ack("iot5/uji/g00-b02/ota/status", ok, "uji", "ota-000001").is_none());
        assert!(urai_ack("iot5/uji/g00-b02/ota/ack", b"bukan json", "uji", "ota-000001").is_none());
        let neg = br#"{"campaign_id":"ota-000001","seq":-1,"diterima":true,"chunk_hash_cocok":true}"#;
        assert!(urai_ack("iot5/uji/g00-b02/ota/ack", neg, "uji", "ota-000001").is_none());
    }

    #[test]
    fn status_jendela_mendahulukan_kirim_ulang_dan_tidak_hitung_ganda() {
        let t = Instant::now();
        let mut s = StatusJendela::baru(6, 2);
        s.cwnd = 1;

        assert_eq!(s.ambil_berikut(), Some(0));
        s.coba[0] = 1;
        s.di_udara.insert(0, t);
        s.akui(0, t, true);
        assert_eq!(s.cwnd, 2, "jendela tumbuh setelah satu jendela penuh terkonfirmasi");
        assert_eq!(s.sisa, 5);

        assert_eq!(s.ambil_berikut(), Some(1));
        s.di_udara.insert(1, t);
        assert_eq!(s.ambil_berikut(), Some(2));
        s.di_udara.insert(2, t);
        s.tolak(1);
        assert_eq!(s.ambil_berikut(), Some(1), "potongan NAK dikirim ulang lebih dulu");

        s.akui(2, t, true);
        s.akui(2, t, true);
        assert_eq!(s.sisa, 4, "ACK duplikat QoS 1 tidak dihitung dua kali");

        s.akui(5, t, false); // ACK dari jalur basis data untuk potongan yang belum dikirim
        s.di_udara.insert(1, t);
        s.akui(1, t, true);
        assert!(s.cwnd <= 2, "jendela tidak pernah melebihi batas");
        assert_eq!(s.ambil_berikut(), Some(3));
        assert_eq!(s.ambil_berikut(), Some(4));
        assert_eq!(s.ambil_berikut(), None, "potongan yang sudah diakui dilewati");
        assert_eq!(s.sisa, 2);
    }

    #[test]
    fn rto_adaptif_tetap_dalam_batas() {
        let mut r = PenaksirRtt::baru();
        assert_eq!(r.rto, RTO_AWAL);
        for _ in 0..20 {
            r.sampel(Duration::from_millis(50));
        }
        assert_eq!(r.rto, RTO_MIN);
        for _ in 0..30 {
            r.sampel(Duration::from_secs(5));
        }
        assert!(r.rto > Duration::from_secs(5) && r.rto <= RTO_MAKS);
        for _ in 0..10 {
            r.mundur();
        }
        assert_eq!(r.rto, RTO_MAKS);
    }

    /// Simulasi ujung ke ujung melalui broker MQTT lokal tanpa autentikasi
    /// (default 127.0.0.1:1883; ubah lewat UJI_MQTT_HOST / UJI_MQTT_PORT).
    /// Perangkat tiruan memproses potongan secara lambat, membuang beberapa potongan
    /// sekali, dan mengirim satu NAK. Diperiksa: biner utuh, antrean perangkat <= jendela.
    /// Jalankan: cargo test -p dasbor -- --ignored --nocapture
    #[tokio::test(flavor = "multi_thread", worker_threads = 4)]
    #[ignore]
    async fn e2e_jendela_ack_dengan_broker_lokal() {
        let host = std::env::var("UJI_MQTT_HOST").unwrap_or_else(|_| "127.0.0.1".into());
        let port: u16 = std::env::var("UJI_MQTT_PORT")
            .ok()
            .and_then(|p| p.parse().ok())
            .unwrap_or(1883);
        let pid = std::process::id();
        let tenant = "ujijendela".to_string();
        let dev = "sim-01".to_string();
        let cid = format!("ota-uji-{pid}");
        let jendela = 4usize;
        let ukuran = 256usize;
        let bytes: Vec<u8> = (0..ukuran * 60 + 100).map(|i| (i * 31 % 251) as u8).collect();
        let n = bytes.len().div_ceil(ukuran);
        let dibuang_sekali: HashSet<usize> = [10, 30, 31].into_iter().collect();
        let nak_sekali = 5usize;

        // --- Perangkat tiruan ---
        let mut o = MqttOptions::new(format!("sim-perangkat-{pid}"), &host, port);
        o.set_max_packet_size(64 * 1024, 64 * 1024)
            .set_keep_alive(Duration::from_secs(30));
        let (dcli, mut dev_loop) = AsyncClient::new(o, 256);
        dcli.subscribe(format!("iot5/{tenant}/{dev}/ota/chunk"), QoS::AtLeastOnce)
            .await
            .unwrap();
        let (tx_chunk, mut rx_chunk) = mpsc::unbounded_channel::<Value>();
        let antre = Arc::new(AtomicUsize::new(0));
        let antre_maks = Arc::new(AtomicUsize::new(0));
        {
            let antre = Arc::clone(&antre);
            let antre_maks = Arc::clone(&antre_maks);
            tokio::spawn(async move {
                loop {
                    match dev_loop.poll().await {
                        Ok(Event::Incoming(Packet::Publish(p))) => {
                            if let Ok(v) = serde_json::from_slice::<Value>(&p.payload) {
                                let q = antre.fetch_add(1, Ordering::SeqCst) + 1;
                                antre_maks.fetch_max(q, Ordering::SeqCst);
                                let _ = tx_chunk.send(v);
                            }
                        }
                        Ok(_) => {}
                        Err(e) => panic!("broker uji tidak terjangkau: {e}"),
                    }
                }
            });
        }
        let diterima: Arc<Mutex<HashMap<usize, Vec<u8>>>> = Arc::new(Mutex::new(HashMap::new()));
        {
            let dcli = dcli.clone();
            let diterima = Arc::clone(&diterima);
            let antre = Arc::clone(&antre);
            let (tenant, dev, cid) = (tenant.clone(), dev.clone(), cid.clone());
            tokio::spawn(async move {
                let mut sudah_buang = HashSet::new();
                let mut sudah_nak = false;
                while let Some(v) = rx_chunk.recv().await {
                    sleep(Duration::from_millis(30)).await; // tulis Flash yang lambat
                    antre.fetch_sub(1, Ordering::SeqCst);
                    let seq = v["seq"].as_u64().unwrap() as usize;
                    if dibuang_sekali.contains(&seq) && sudah_buang.insert(seq) {
                        continue; // potongan hilang, tanpa ACK
                    }
                    let data = B64.decode(v["data"].as_str().unwrap()).unwrap();
                    let mut hash_ok = hex::encode(Sha256::digest(&data)) == v["chunk_sha256"].as_str().unwrap();
                    if seq == nak_sekali && !sudah_nak {
                        sudah_nak = true;
                        hash_ok = false;
                    }
                    if hash_ok {
                        diterima.lock().unwrap().insert(seq, data);
                    }
                    let ack = json!({"campaign_id": cid, "seq": seq, "diterima": true, "chunk_hash_cocok": hash_ok});
                    let _ = dcli
                        .publish(format!("iot5/{tenant}/{dev}/ota/ack"), QoS::AtLeastOnce, false, ack.to_string())
                        .await;
                }
            });
        }

        // --- Sisi peladen (jalur yang sama dengan post_ota_kampanye) ---
        let mut so = MqttOptions::new(format!("sim-peladen-{pid}"), &host, port);
        so.set_max_packet_size(64 * 1024, 64 * 1024)
            .set_keep_alive(Duration::from_secs(30))
            .set_inflight(50);
        let (scli, mut srv_loop) = AsyncClient::new(so, 64);
        let (tx_ack, rx_ack) = mpsc::unbounded_channel();
        {
            let (tenant, cid) = (tenant.clone(), cid.clone());
            tokio::spawn(async move {
                loop {
                    match srv_loop.poll().await {
                        Ok(Event::Incoming(Packet::Publish(p))) => {
                            if let Some((_, a)) = urai_ack(&p.topic, &p.payload, &tenant, &cid) {
                                let _ = tx_ack.send(a);
                            }
                        }
                        Ok(_) => {}
                        Err(e) => panic!("broker uji tidak terjangkau: {e}"),
                    }
                }
            });
        }
        scli.subscribe(format!("iot5/{tenant}/{dev}/ota/ack"), QoS::AtLeastOnce)
            .await
            .unwrap();
        sleep(Duration::from_millis(700)).await;

        // Basis data sengaja tidak terjangkau: pemeriksaan status gagal lunak
        let pool = PgPoolOptions::new()
            .acquire_timeout(Duration::from_millis(200))
            .connect_lazy("postgres://uji:uji@127.0.0.1:1/uji")
            .unwrap();
        let ctx = Arc::new(KonteksJendela {
            client: scli.clone(),
            pool,
            tenant: tenant.clone(),
            cid: cid.clone(),
            kampanye_id: 0,
            bytes: Arc::new(bytes.clone()),
            ukuran_potongan: ukuran,
            jumlah_potongan: n as i32,
            jendela,
            jeda_ms: 5,
            deadline: Instant::now() + Duration::from_secs(90),
        });
        let mulai = Instant::now();
        let hasil = kirim_berjendela(ctx, dev.clone(), rx_ack).await;
        let durasi = mulai.elapsed();
        assert!(matches!(hasil, HasilJendela::Lengkap), "hasil: {hasil:?}");

        sleep(Duration::from_millis(300)).await;
        let d = diterima.lock().unwrap();
        assert_eq!(d.len(), n, "semua potongan harus diterima perangkat");
        let rakit: Vec<u8> = (0..n).flat_map(|i| d[&i].clone()).collect();
        assert_eq!(rakit, bytes, "biner rakitan perangkat harus identik");
        let maks = antre_maks.load(Ordering::SeqCst);
        eprintln!("uji jendela: {n} potongan, antrean perangkat maks={maks}, durasi={:.1}s", durasi.as_secs_f64());
        assert!(maks <= jendela, "antrean perangkat {maks} melebihi jendela {jendela}");
    }
}
