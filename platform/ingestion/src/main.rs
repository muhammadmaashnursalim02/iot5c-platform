mod valid;
use rumqttc::{AsyncClient, Event, Incoming, MqttOptions, QoS};
use sqlx::postgres::PgPoolOptions;
use std::time::Duration;
use valid::Skema;

fn env(k: &str, d: &str) -> String {
    std::env::var(k).unwrap_or_else(|_| d.to_string())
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

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    dotenvy::dotenv().ok();
    let tenant = env("TENANT", "uji");
    let batas_hilang: i64 = env("BATAS_HILANG_DETIK", "90").parse().unwrap_or(90);
    let skema = muat_skema();
    let pool = PgPoolOptions::new().max_connections(5).connect(&env("DATABASE_URL", "")).await?;

    // Pengawas tenggat hilang kontak: perangkat online yang tak kirim kabar > BATAS_HILANG_DETIK ditandai offline_hilang
    let pool_pengawas = pool.clone();
    tokio::spawn(async move {
        let mut t = tokio::time::interval(Duration::from_secs(5));
        loop {
            t.tick().await;
            let _ = sqlx::query(
                "UPDATE perangkat SET keadaan='offline_hilang', alasan_state='timeout', state_diperbarui=now() \
                 WHERE keadaan='online' AND terakhir_terlihat < now() - ($1 * interval '1 second')",
            )
            .bind(batas_hilang)
            .execute(&pool_pengawas)
            .await;
        }
    });

    let mut o = MqttOptions::new("ingestion-5c", env("MQTT_HOST", "127.0.0.1"), env("MQTT_PORT", "1884").parse()?);
    o.set_keep_alive(Duration::from_secs(30)).set_clean_session(false);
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
            hitung(pool, dev, "ditolak").await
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
                    "INSERT INTO kejadian(device_id,msg_id,jenis,tingkat,synthetic,muatan) \
                     VALUES($1,$2,$3,$4,$5,$6) ON CONFLICT (device_id,msg_id) DO NOTHING",
                )
                .bind(dev)
                .bind(s("msg_id"))
                .bind(s("jenis"))
                .bind(s("tingkat"))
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
            if sub == "ota/status" || sub == "ota/ack" {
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
    if sub == "ota/status" {
        if let Some(st) = v.get("state").and_then(|x| x.as_str()) {
            // Status OTA berasal dari perangkat; batasi ke state kontrak agar payload
            // arbitrary tidak masuk DB dan status terminal tetap dapat diaudit.
            const STATES: [&str; 10] = [
                "IDLE", "OFFERED", "DOWNLOADING", "VERIFYING", "READY_TO_BOOT", "REBOOTING",
                "SELF_TEST", "CONFIRMED", "FAILED", "ROLLED_BACK",
            ];
            if !STATES.contains(&st) {
                return Ok(());
            }
            let alasan = v
                .get("alasan")
                .or_else(|| v.get("error"))
                .or_else(|| v.get("reason"))
                .and_then(|x| x.as_str());
            sqlx::query(
                "UPDATE ota_perangkat SET \
                 state_diperbarui = CASE WHEN keadaan IS DISTINCT FROM $1 THEN now() ELSE state_diperbarui END, \
                 keadaan=$1, alasan_gagal=CASE WHEN $1 IN ('FAILED','ROLLED_BACK') THEN COALESCE($2, alasan_gagal) ELSE alasan_gagal END, diperbarui=now() \
                 WHERE device_id=$3 AND kampanye_id=(SELECT max(kampanye_id) FROM ota_perangkat WHERE device_id=$3)",
            )
            .bind(st)
            .bind(alasan)
            .bind(dev)
            .execute(pool)
            .await?;
        }
    } else if sub == "ota/ack" {
        if let Some(idx) = v.get("chunk_idx").and_then(|x| x.as_i64()) {
            if idx < 0 || idx > i32::MAX as i64 - 1 {
                return Ok(());
            }
            sqlx::query(
                "UPDATE ota_perangkat SET potongan_diterima=GREATEST(potongan_diterima, $1), diperbarui=now() \
                 WHERE device_id=$2 AND kampanye_id=(SELECT max(kampanye_id) FROM ota_perangkat WHERE device_id=$2)",
            )
            .bind((idx + 1) as i32)
            .bind(dev)
            .execute(pool)
            .await?;
        }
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
