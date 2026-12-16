use axum::{
    extract::{DefaultBodyLimit, Query, State},
    http::{header, StatusCode},
    routing::{get, post},
    Json, Router,
};
use base64::{engine::general_purpose::STANDARD as B64, Engine as _};
use rumqttc::{AsyncClient, MqttOptions, QoS};
use serde::Deserialize;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use sqlx::{postgres::PgPoolOptions, PgPool, Row};
use std::{path::PathBuf, time::Duration};
use tokio::time::sleep;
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
    catatan: Option<String>,
    data_b64: String,
}

#[derive(Deserialize)]
struct KampanyeOtaReq {
    versi: String,
    device_ids: Vec<String>,
    ukuran_potongan: Option<i32>,
    jeda_ms: Option<u64>,
}

type ApiErr = (StatusCode, Json<Value>);

fn err_resp(code: StatusCode, msg: impl Into<String>) -> ApiErr {
    (code, Json(json!({ "error": msg.into() })))
}

#[tokio::main]
async fn main() {
    if let Err(e) = run().await {
        eprintln!("dasbor error: {e}");
        std::process::exit(1);
    }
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

    let ota_dir = PathBuf::from(std::env::var("OTA_DIR").unwrap_or_else(|_| "ota_bin".into()));
    let hasil_dir = PathBuf::from(std::env::var("HASIL_DIR").unwrap_or_else(|_| "hasil".into()));
    std::fs::create_dir_all(&ota_dir).map_err(|e| e.to_string())?;
    std::fs::create_dir_all(&hasil_dir).map_err(|e| e.to_string())?;

    let pool = PgPoolOptions::new()
        .max_connections(8)
        .acquire_timeout(Duration::from_secs(10))
        .connect(&db_url)
        .await
        .map_err(|e| format!("Koneksi PostgreSQL gagal: {e}"))?;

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
    };

    let app = Router::new()
        .route("/api/ringkasan", get(get_ringkasan))
        .route("/api/inferensi", get(get_inferensi))
        .route("/api/ota/registri", get(get_ota_registri))
        .route("/api/ota/unggah", post(post_ota_unggah))
        .route("/api/ota/kampanye", post(post_ota_kampanye))
        .layer(DefaultBodyLimit::max(16 * 1024 * 1024))
        .fallback_service(ServeDir::new(&web_dir))
        .with_state(state);

    let listener = tokio::net::TcpListener::bind(("127.0.0.1", port))
        .await
        .map_err(|e| format!("Gagal bind port {port}: {e}"))?;
    println!("dasbor: http://127.0.0.1:{port} (web={web_dir})");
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

    // D5: Surat mati terbaru
    let surat_mati: Vec<Value> = sqlx::query_scalar(
        r#"
        SELECT to_jsonb(sm) FROM (
            SELECT
                id,
                topik,
                alasan,
                COALESCE(versi_skema, '-') AS versi_skema,
                waktu_terima,
                left(convert_from(muatan, 'UTF8'), 160) AS cuplikan
            FROM surat_mati
            ORDER BY id DESC
            LIMIT 25
        ) sm
        "#,
    )
    .fetch_all(&st.pool)
    .await
    .unwrap_or_default();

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
                muatan
            FROM kejadian
            WHERE ($1::boolean = true OR synthetic = false)
            ORDER BY waktu_terima DESC, id DESC
            LIMIT 50
        ) k
        "#,
    )
    .bind(inc_syn)
    .fetch_all(&st.pool)
    .await
    .map_err(|e| err_resp(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;

    // D4: Kemajuan kampanye OTA per perangkat + lama di keadaan + deteksi mandek (>60 detik pada state transisi)
    let ota_perangkat: Vec<Value> = sqlx::query_scalar(
        r#"
        SELECT to_jsonb(o) FROM (
            SELECT
                op.kampanye_id,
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
            "perangkat": perangkat,
            "penghitung": {
                "total": { "diterima": d_tot, "ditolak": t_tot, "duplikat": u_tot },
                "per_perangkat": penghitung_dev
            },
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
        "SELECT to_jsonb(f) FROM (SELECT versi, sha256, ukuran, COALESCE(catatan,'') AS catatan, diunggah FROM firmware ORDER BY diunggah DESC) f"
    )
    .fetch_all(&st.pool)
    .await
    .map_err(|e| err_resp(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;

    let kampanye: Vec<Value> = sqlx::query_scalar(
        "SELECT to_jsonb(k) FROM (SELECT id, versi, ukuran_potongan, jumlah_potongan, dibuat FROM kampanye_ota ORDER BY id DESC LIMIT 30) k"
    )
    .fetch_all(&st.pool)
    .await
    .map_err(|e| err_resp(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;

    Ok((
        [(header::CACHE_CONTROL, "no-store")],
        Json(json!({ "firmware": firmware, "kampanye": kampanye })),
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
        "INSERT INTO firmware(versi, sha256, ukuran, catatan) VALUES($1,$2,$3,$4) \
         ON CONFLICT (versi) DO UPDATE SET sha256=EXCLUDED.sha256, ukuran=EXCLUDED.ukuran, catatan=EXCLUDED.catatan, diunggah=now()",
    )
    .bind(versi)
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
        "sha256": sha_hex,
        "ukuran": ukuran
    })))
}

async fn ekspor_registri_csv(st: &AppState) -> Result<(), String> {
    let rows = sqlx::query("SELECT versi, sha256, ukuran, COALESCE(catatan,''), diunggah::text FROM firmware ORDER BY diunggah DESC")
        .fetch_all(&st.pool)
        .await
        .map_err(|e| e.to_string())?;
    let mut csv = String::from("versi,sha256,ukuran,catatan,diunggah\n");
    for r in rows {
        let v: String = r.try_get(0).unwrap_or_default();
        let s: String = r.try_get(1).unwrap_or_default();
        let u: i64 = r.try_get(2).unwrap_or(0);
        let c: String = r.try_get::<String, _>(3).unwrap_or_default().replace('"', "'");
        let d: String = r.try_get(4).unwrap_or_default();
        csv.push_str(&format!("{v},{s},{u},\"{c}\",{d}\n"));
    }
    std::fs::write(st.hasil_dir.join("registri_firmware.csv"), csv).map_err(|e| e.to_string())
}

async fn post_ota_kampanye(
    State(st): State<AppState>,
    Json(req): Json<KampanyeOtaReq>,
) -> Result<Json<Value>, ApiErr> {
    if req.device_ids.is_empty() {
        return Err(err_resp(StatusCode::BAD_REQUEST, "Pilih minimal 1 perangkat sasaran"));
    }
    let fw_row = sqlx::query("SELECT sha256, ukuran, COALESCE(catatan,'') AS catatan FROM firmware WHERE versi=$1")
        .bind(&req.versi)
        .fetch_optional(&st.pool)
        .await
        .map_err(|e| err_resp(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?
        .ok_or_else(|| err_resp(StatusCode::NOT_FOUND, "Versi firmware belum terdaftar"))?;

    let sha256: String = fw_row.try_get("sha256").unwrap_or_default();
    let ukuran: i64 = fw_row.try_get("ukuran").unwrap_or(0);
    let catatan: String = fw_row.try_get("catatan").unwrap_or_default();
    let bin_path = st.ota_dir.join(format!("{}.bin", req.versi));
    let bytes = std::fs::read(&bin_path)
        .map_err(|_| err_resp(StatusCode::NOT_FOUND, "Berkas .bin tidak ditemukan di server"))?;

    let ukuran_potongan = req.ukuran_potongan.unwrap_or(1024).clamp(128, 4096) as usize;
    let jumlah_potongan = bytes.chunks(ukuran_potongan).len() as i32;
    let jeda_ms = req.jeda_ms.unwrap_or(25).clamp(5, 500);

    let kampanye_id: i64 = sqlx::query_scalar(
        "INSERT INTO kampanye_ota(versi, ukuran_potongan, jumlah_potongan) VALUES($1,$2,$3) RETURNING id",
    )
    .bind(&req.versi)
    .bind(ukuran_potongan as i32)
    .bind(jumlah_potongan)
    .fetch_one(&st.pool)
    .await
    .map_err(|e| err_resp(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;

    for dev in &req.device_ids {
        sqlx::query(
            "INSERT INTO ota_perangkat(kampanye_id, device_id, keadaan, potongan_diterima, state_diperbarui, diperbarui) \
             VALUES($1,$2,'OFFERED',0,now(),now())",
        )
        .bind(kampanye_id)
        .bind(dev)
        .execute(&st.pool)
        .await
        .map_err(|e| err_resp(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;
    }

    // Terbitkan offer + potongan di tugas latar belakang agar HTTP merespons cepat
    let st_bg = st.clone();
    let versi = req.versi.clone();
    let devs = req.device_ids.clone();
    tokio::spawn(async move {
        let mut opts = MqttOptions::new(
            format!("dasbor-ota-{kampanye_id}"),
            &st_bg.mqtt_host,
            st_bg.mqtt_port,
        );
        opts.set_keep_alive(Duration::from_secs(20));
        if !st_bg.mqtt_user.is_empty() {
            opts.set_credentials(&st_bg.mqtt_user, &st_bg.mqtt_pass);
        }
        let (client, mut eventloop) = AsyncClient::new(opts, 64);
        tokio::spawn(async move {
            while eventloop.poll().await.is_ok() {}
        });

        for dev in &devs {
            let manifes = json!({
                "schema_version": "1.0",
                "kampanye_id": kampanye_id,
                "device_id": dev,
                "versi": versi,
                "sha256": sha256,
                "ukuran": ukuran,
                "ukuran_potongan": ukuran_potongan,
                "jumlah_potongan": jumlah_potongan,
                "catatan": catatan,
            });
            let topik_offer = format!("iot5/{}/{}/ota/offer", st_bg.tenant, dev);
            let _ = client
                .publish(topik_offer, QoS::AtLeastOnce, false, manifes.to_string())
                .await;
        }
        sleep(Duration::from_millis(120)).await;

        for (idx, chunk) in bytes.chunks(ukuran_potongan).enumerate() {
            let mut h = Sha256::new();
            h.update(chunk);
            let c_sha = hex::encode(h.finalize());
            let c_b64 = B64.encode(chunk);
            for dev in &devs {
                let muatan = json!({
                    "kampanye_id": kampanye_id,
                    "versi": versi,
                    "chunk_idx": idx,
                    "jumlah_potongan": jumlah_potongan,
                    "sha256": c_sha,
                    "data_b64": c_b64,
                });
                let topik_chunk = format!("iot5/{}/{}/ota/chunk", st_bg.tenant, dev);
                let _ = client
                    .publish(topik_chunk, QoS::AtLeastOnce, false, muatan.to_string())
                    .await;
            }
            sleep(Duration::from_millis(jeda_ms)).await;
        }
        sleep(Duration::from_millis(200)).await;
        let _ = client.disconnect().await;
    });

    Ok(Json(json!({
        "ok": true,
        "kampanye_id": kampanye_id,
        "versi": req.versi,
        "jumlah_potongan": jumlah_potongan
    })))
}
