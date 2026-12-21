mod valid;
use rumqttc::{AsyncClient, Event, Incoming, MqttOptions, QoS};
use sqlx::postgres::PgPoolOptions;
use std::time::Duration;
use valid::Skema;

fn env(k: &str, d: &str) -> String {
    std::env::var(k).unwrap_or_else(|_| d.to_string())
}

fn id_sah(dev: &str) -> bool {
    !dev.is_empty()
        && dev.len() <= 64
        && dev
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
}

fn muat_skema() -> Skema {
    if let Ok(jalur) = std::env::var("SKEMA_PATH") {
        if let Ok(isi) = std::fs::read_to_string(&jalur) {
            if let Ok(s) = Skema::dari_str(&isi) {
                return s;
            }
        }
    }
    for calon in ["platform/skema/muatan_v1.0.json", "skema/muatan_v1.0.json", "../skema/muatan_v1.0.json"] {
        if let Ok(isi) = std::fs::read_to_string(calon) {
            if let Ok(s) = Skema::dari_str(&isi) {
                return s;
            }
        }
    }
    Skema::baku()
}

async fn hubung_db(db_url: &str) -> Result<sqlx::PgPool, sqlx::Error> {
    let mut coba = 0u8;
    loop {
        match PgPoolOptions::new()
            .max_connections(5)
            .acquire_timeout(Duration::from_secs(10))
            .connect(db_url)
            .await
        {
            Ok(p) => return Ok(p),
            Err(e) if coba < 14 => {
                coba += 1;
                eprintln!("DB belum siap (coba {coba}/15): {e}; ulang 2d");
                tokio::time::sleep(Duration::from_secs(2)).await;
            }
            Err(e) => return Err(e),
        }
    }
}

async fn siapkan_skema(pool: &sqlx::PgPool) -> Result<(), sqlx::Error> {
    if std::env::var("AUTO_MIGRATE").as_deref() == Ok("0") {
        return Ok(());
    }
    let mut conn = pool.acquire().await?;
    sqlx::query("SELECT pg_advisory_lock(505105)")
        .execute(&mut *conn)
        .await?;
    let mut res: Result<(), sqlx::Error> = Ok(());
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
            eprintln!("galat migrasi {nama}: {e}");
            res = Err(e);
            break;
        }
    }
    let _ = sqlx::query("SELECT pg_advisory_unlock(505105)")
        .execute(&mut *conn)
        .await;
    res
}

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    dotenvy::dotenv().ok();
    let tenant = env("TENANT", "uji");
    let batas_hilang: i64 = env("BATAS_HILANG_DETIK", "90").parse().unwrap_or(90);
    let skema = muat_skema();
    let pool = hubung_db(&env("DATABASE_URL", "")).await?;
    siapkan_skema(&pool).await?;

    // Pengawas tenggat hilang kontak: perangkat online yang tak kirim kabar > BATAS_HILANG_DETIK ditandai offline_hilang
    let pool_pengawas = pool.clone();
    tokio::spawn(async move {
        let mut t = tokio::time::interval(Duration::from_secs(5));
        loop {
            t.tick().await;
            let _ = sqlx::query(
                "WITH u AS (\
                   UPDATE perangkat SET keadaan='offline_hilang', alasan_state='timeout', state_diperbarui=now() \
                   WHERE keadaan='online' AND terakhir_terlihat < now() - ($1 * interval '1 second') \
                   RETURNING device_id\
                 ) \
                 INSERT INTO riwayat_state_perangkat(device_id, keadaan, alasan) \
                 SELECT device_id, 'offline_hilang', 'timeout' FROM u",
            )
            .bind(batas_hilang)
            .execute(&pool_pengawas)
            .await;
        }
    });

    let mut o = MqttOptions::new("ingestion-5c", env("MQTT_HOST", "127.0.0.1"), env("MQTT_PORT", "1884").parse()?);
    o.set_keep_alive(Duration::from_secs(30))
        .set_clean_session(false)
        .set_max_packet_size(64 * 1024, 64 * 1024);
    if let Ok(u) = std::env::var("MQTT_USER") {
        if !u.is_empty() {
            o.set_credentials(u, env("MQTT_PASS", ""));
        }
    }
    let (c, mut loop_) = AsyncClient::new(o, 200);
    let filt = format!("iot5/{tenant}/+/+/+");
    c.subscribe(&filt, QoS::AtLeastOnce).await?;
    eprintln!("ingestion: langganan {filt} (batas_hilang={batas_hilang}d)");
    loop {
        match loop_.poll().await {
            Ok(Event::Incoming(Incoming::ConnAck(_))) => {
                let c_sub = c.clone();
                let filt_sub = filt.clone();
                tokio::spawn(async move {
                    let _ = c_sub.subscribe(&filt_sub, QoS::AtLeastOnce).await;
                });
            }
            Ok(Event::Incoming(Incoming::Publish(p))) => {
                if let Err(e) = tangani(&pool, &skema, &p.topic, &p.payload, p.retain).await {
                    eprintln!("galat DB: {e}");
                }
            }
            Ok(_) => {}
            Err(e) => {
                eprintln!("mqtt: {e}; coba lagi");
                tokio::time::sleep(Duration::from_secs(2)).await;
            }
        }
    }
}

async fn tangani(pool: &sqlx::PgPool, skema: &Skema, topik: &str, isi: &[u8], retain: bool) -> Result<(), sqlx::Error> {
    let bag: Vec<&str> = topik.split('/').collect();
    // iot5/{tenant}/{device}/{kategori}/{subtopik}
    if bag.len() != 5 {
        return Ok(());
    }
    let (tenant, dev, sub) = (bag[1], bag[2], format!("{}/{}", bag[3], bag[4]));
    if !matches!(
        sub.as_str(),
        "telemetry/inference" | "telemetry/raw" | "telemetry/health" | "event/alarm" | "ota/status" | "ota/ack" | "state/online"
    ) {
        return Ok(());
    }
    match skema.periksa(isi, dev, &sub) {
        Err(t) => {
            sqlx::query("INSERT INTO surat_mati(muatan,alasan,topik,versi_skema) VALUES($1,$2,$3,$4)")
                .bind(isi)
                .bind(t.alasan())
                .bind(topik)
                .bind(skema.versi_utama())
                .execute(pool)
                .await?;
            let dev_hitung = if id_sah(dev) { dev } else { "_tidak_sah" };
            hitung(pool, dev_hitung, "ditolak").await
        }
        Ok(l) => {
            let v = &l.nilai;
            let s = |k: &str| v.get(k).and_then(|x| x.as_str()).map(str::to_owned);
            let ts = s("ts")
                .and_then(|x| chrono::DateTime::parse_from_rfc3339(&x).ok())
                .map(|d| d.with_timezone(&chrono::Utc));
            let sinkron = v["ts_sync"].as_bool().unwrap_or(false);
            let ts_pakai = if sinkron { ts } else { None };
            let r = if sub == "event/alarm" {
                sqlx::query(
                    "INSERT INTO kejadian(device_id,msg_id,jenis,tingkat,schema_version,mode,ts,synthetic,muatan) \
                     VALUES($1,$2,$3,$4,$5,$6,$7,$8,$9) ON CONFLICT (device_id,msg_id) DO NOTHING",
                )
                .bind(dev)
                .bind(s("msg_id"))
                .bind(s("jenis"))
                .bind(s("tingkat"))
                .bind(s("schema_version"))
                .bind(s("mode"))
                .bind(ts_pakai)
                .bind(v["synthetic"].as_bool().unwrap_or(false))
                .bind(v)
                .execute(pool)
                .await?
            } else {
                sqlx::query(
                    "INSERT INTO telemetri(device_id,msg_id,topik,schema_version,ts,ts_sync,uptime_ms,fw_version,mode,synthetic,di_luar_rentang,muatan) \
                     VALUES($1,$2,$3,$4,$5,$6,$7,$8,$9,$10,$11,$12) ON CONFLICT (device_id,msg_id) DO NOTHING",
                )
                .bind(dev)
                .bind(s("msg_id"))
                .bind(&sub)
                .bind(s("schema_version"))
                .bind(ts_pakai)
                .bind(sinkron)
                .bind(v["uptime_ms"].as_i64())
                .bind(s("fw_version"))
                .bind(s("mode"))
                .bind(v["synthetic"].as_bool().unwrap_or(false))
                .bind(l.di_luar_rentang)
                .bind(v)
                .execute(pool)
                .await?
            };

            perbarui_perangkat(pool, tenant, dev, &sub, v, retain).await?;
            if r.rows_affected() > 0 && (sub == "ota/status" || sub == "ota/ack") {
                perbarui_ota(pool, dev, &sub, v).await?;
            }

            if r.rows_affected() == 0 {
                // Pesan retained state/online yang dikirim ulang saat ingestion sambung ulang bukan duplikat telemetri baru
                if !(retain && sub == "state/online") {
                    hitung(pool, dev, "duplikat").await?;
                }
            } else {
                hitung(pool, dev, "diterima").await?;
            }
            Ok(())
        }
    }
}

async fn perbarui_perangkat(
    pool: &sqlx::PgPool,
    tenant: &str,
    dev: &str,
    sub: &str,
    v: &serde_json::Value,
    retain: bool,
) -> Result<(), sqlx::Error> {
    let fw = v.get("fw_version").and_then(|x| x.as_str());
    let slot = v.get("slot_aktif").and_then(|x| x.as_str());
    if sub == "state/online" {
        let (keadaan, alasan) = valid::keadaan_dari_state(v);
        sqlx::query(
            "INSERT INTO riwayat_state_perangkat(device_id, keadaan, alasan) \
             SELECT $1, $2, $3 \
             WHERE NOT EXISTS (SELECT 1 FROM perangkat WHERE device_id=$1 AND keadaan=$2)",
        )
        .bind(dev)
        .bind(keadaan)
        .bind(&alasan)
        .execute(pool)
        .await?;

        sqlx::query(
            "INSERT INTO perangkat(device_id,tenant,fw_version,slot_aktif,terakhir_terlihat,alasan_state,state_diperbarui,keadaan) \
             VALUES($1,$2,$3,$4,now(),$5,now(),$6) \
             ON CONFLICT (device_id) DO UPDATE SET \
               tenant=EXCLUDED.tenant, \
               fw_version=COALESCE(EXCLUDED.fw_version, perangkat.fw_version), \
               slot_aktif=COALESCE(EXCLUDED.slot_aktif, perangkat.slot_aktif), \
               terakhir_terlihat=CASE WHEN EXCLUDED.keadaan='online' THEN now() ELSE COALESCE(perangkat.terakhir_terlihat, now()) END, \
               alasan_state=EXCLUDED.alasan_state, \
               state_diperbarui=CASE WHEN perangkat.keadaan IS DISTINCT FROM EXCLUDED.keadaan THEN now() ELSE perangkat.state_diperbarui END, \
               keadaan=EXCLUDED.keadaan",
        )
        .bind(dev)
        .bind(tenant)
        .bind(fw)
        .bind(slot)
        .bind(alasan)
        .bind(keadaan)
        .execute(pool)
        .await?;
    } else if !retain {
        sqlx::query(
            "INSERT INTO riwayat_state_perangkat(device_id, keadaan, alasan) \
             SELECT $1, 'online', 'telemetri' \
             WHERE NOT EXISTS (SELECT 1 FROM perangkat WHERE device_id=$1 AND keadaan='online')",
        )
        .bind(dev)
        .execute(pool)
        .await?;

        // D2: versi firmware di dasbor diambil langsung dari telemetri perangkat
        sqlx::query(
            "INSERT INTO perangkat(device_id,tenant,fw_version,slot_aktif,terakhir_terlihat,alasan_state,state_diperbarui,keadaan) \
             VALUES($1,$2,$3,$4,now(),'telemetri',now(),'online') \
             ON CONFLICT (device_id) DO UPDATE SET \
               tenant=EXCLUDED.tenant, \
               fw_version=EXCLUDED.fw_version, \
               slot_aktif=COALESCE(EXCLUDED.slot_aktif, perangkat.slot_aktif), \
               terakhir_terlihat=now(), \
               state_diperbarui=CASE WHEN perangkat.keadaan IS DISTINCT FROM 'online' THEN now() ELSE perangkat.state_diperbarui END, \
               alasan_state=CASE WHEN perangkat.keadaan IS DISTINCT FROM 'online' THEN 'telemetri' ELSE perangkat.alasan_state END, \
               keadaan='online'",
        )
        .bind(dev)
        .bind(tenant)
        .bind(fw)
        .bind(slot)
        .execute(pool)
        .await?;
    }
    Ok(())
}

async fn perbarui_ota(pool: &sqlx::PgPool, dev: &str, sub: &str, v: &serde_json::Value) -> Result<(), sqlx::Error> {
    let (kamp_id, jml_potongan): (i64, i32) = if let Some(cid) = v.get("campaign_id").and_then(|x| x.as_str()) {
        let Some(row) = sqlx::query_as::<_, (i64, i32)>(
            "SELECT id, jumlah_potongan FROM kampanye_ota WHERE campaign_id=$1",
        )
        .bind(cid)
        .fetch_optional(pool)
        .await? else {
            eprintln!("ota: campaign_id '{cid}' tidak ditemukan untuk {dev}");
            return Ok(());
        };
        row
    } else {
        let Some(row) = sqlx::query_as::<_, (i64, i32)>(
            "SELECT k.id, k.jumlah_potongan FROM ota_perangkat op \
             JOIN kampanye_ota k ON k.id = op.kampanye_id \
             WHERE op.device_id=$1 ORDER BY op.kampanye_id DESC LIMIT 1",
        )
        .bind(dev)
        .fetch_optional(pool)
        .await? else {
            return Ok(());
        };
        row
    };

    if sub == "ota/status" {
        if let Some(st) = v.get("state").and_then(|x| x.as_str()) {
            const STATES: [&str; 10] = [
                "IDLE", "OFFERED", "DOWNLOADING", "VERIFYING", "READY_TO_BOOT", "REBOOTING",
                "SELF_TEST", "CONFIRMED", "FAILED", "ROLLED_BACK",
            ];
            if !STATES.contains(&st) {
                return Ok(());
            }
            let keadaan_lama: Option<String> = sqlx::query_scalar(
                "SELECT keadaan FROM ota_perangkat WHERE kampanye_id=$1 AND device_id=$2",
            )
            .bind(kamp_id)
            .bind(dev)
            .fetch_optional(pool)
            .await?;

            let terminal_lama = matches!(
                keadaan_lama.as_deref(),
                Some("CONFIRMED" | "FAILED" | "ROLLED_BACK")
            );
            if st == "IDLE" && terminal_lama {
                return Ok(());
            }

            let alasan = v
                .get("alasan")
                .or_else(|| v.get("error"))
                .or_else(|| v.get("reason"))
                .and_then(|x| x.as_str());
            let upd = sqlx::query(
                "UPDATE ota_perangkat SET \
                 state_diperbarui = CASE WHEN keadaan IS DISTINCT FROM $1 THEN now() ELSE state_diperbarui END, \
                 keadaan=$1, alasan_gagal=CASE WHEN $1 IN ('FAILED','ROLLED_BACK') THEN COALESCE($2, alasan_gagal) ELSE alasan_gagal END, diperbarui=now() \
                 WHERE kampanye_id=$3 AND device_id=$4",
            )
            .bind(st)
            .bind(alasan)
            .bind(kamp_id)
            .bind(dev)
            .execute(pool)
            .await?;

            if upd.rows_affected() > 0 {
                let prev = v
                    .get("state_sebelumnya")
                    .and_then(|x| x.as_str())
                    .map(str::to_owned)
                    .or(keadaan_lama);
                sqlx::query(
                    "INSERT INTO riwayat_ota_status(kampanye_id, device_id, state, state_sebelumnya, alasan) \
                     VALUES($1, $2, $3, $4, $5)",
                )
                .bind(kamp_id)
                .bind(dev)
                .bind(st)
                .bind(prev)
                .bind(alasan)
                .execute(pool)
                .await?;
            }
        }
    } else if sub == "ota/ack" {
        let Some(seq) = v.get("seq").and_then(|x| x.as_i64()) else {
            return Ok(());
        };
        if seq < 0 || seq >= jml_potongan as i64 {
            return Ok(());
        }
        let diterima = v.get("diterima").and_then(|x| x.as_bool()).unwrap_or(false);
        let chunk_hash_cocok = v.get("chunk_hash_cocok").and_then(|x| x.as_bool()).unwrap_or(false);
        sqlx::query(
            "INSERT INTO ota_potongan_ack(kampanye_id, device_id, seq, diterima, chunk_hash_cocok) \
             VALUES($1, $2, $3, $4, $5) \
             ON CONFLICT (kampanye_id, device_id, seq) DO UPDATE SET \
               diterima = EXCLUDED.diterima, \
               chunk_hash_cocok = EXCLUDED.chunk_hash_cocok, \
               waktu = now()",
        )
        .bind(kamp_id)
        .bind(dev)
        .bind(seq as i32)
        .bind(diterima)
        .bind(chunk_hash_cocok)
        .execute(pool)
        .await?;

        sqlx::query(
            "UPDATE ota_perangkat SET \
             potongan_diterima = (\
               SELECT count(*)::integer FROM ota_potongan_ack \
               WHERE kampanye_id=$1 AND device_id=$2 AND diterima AND chunk_hash_cocok\
             ), \
             diperbarui=now() \
             WHERE kampanye_id=$1 AND device_id=$2",
        )
        .bind(kamp_id)
        .bind(dev)
        .execute(pool)
        .await?;
    }
    Ok(())
}

async fn hitung(pool: &sqlx::PgPool, dev: &str, kolom: &str) -> Result<(), sqlx::Error> {
    let q = format!(
        "INSERT INTO penghitung(device_id,jam,{k}) VALUES($1,date_trunc('hour',now()),1) \
         ON CONFLICT (device_id,jam) DO UPDATE SET {k}=penghitung.{k}+1",
        k = kolom
    );
    sqlx::query(&q).bind(dev).execute(pool).await.map(|_| ())
}
