mod valid;
use rumqttc::{AsyncClient, Event, Incoming, MqttOptions, QoS};
use sqlx::postgres::PgPoolOptions;
use std::time::Duration;

fn env(k: &str, d: &str) -> String { std::env::var(k).unwrap_or_else(|_| d.to_string()) }

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    dotenvy::dotenv().ok();
    let tenant = env("TENANT", "uji");
    let pool = PgPoolOptions::new().max_connections(5).connect(&env("DATABASE_URL", "")).await?;
    let mut o = MqttOptions::new("ingestion-5c", env("MQTT_HOST", "localhost"), env("MQTT_PORT", "1883").parse()?);
    o.set_keep_alive(Duration::from_secs(30)).set_clean_session(false);
    if let Ok(u) = std::env::var("MQTT_USER") { if !u.is_empty() { o.set_credentials(u, env("MQTT_PASS", "")); } }
    let (c, mut loop_) = AsyncClient::new(o, 100);
    let filt = format!("iot5/{tenant}/+/+/+");
    c.subscribe(&filt, QoS::AtLeastOnce).await?;
    eprintln!("ingestion: langganan {filt}");
    loop {
        match loop_.poll().await {
            Ok(Event::Incoming(Incoming::Publish(p))) => {
                if let Err(e) = tangani(&pool, &p.topic, &p.payload).await { eprintln!("galat DB: {e}"); }
            }
            Ok(_) => {}
            Err(e) => { eprintln!("mqtt: {e}; coba lagi"); tokio::time::sleep(Duration::from_secs(2)).await; }
        }
    }
}

async fn tangani(pool: &sqlx::PgPool, topik: &str, isi: &[u8]) -> Result<(), sqlx::Error> {
    let bag: Vec<&str> = topik.split('/').collect();
    // iot5/{tenant}/{device}/{kategori}/{subtopik}
    if bag.len() != 5 { return Ok(()); }
    let (dev, sub) = (bag[2], format!("{}/{}", bag[3], bag[4]));
    if !matches!(sub.as_str(), "telemetry/inference" | "telemetry/raw" | "telemetry/health" | "event/alarm"
        | "ota/status" | "ota/ack" | "state/online") { return Ok(()); }
    match valid::periksa(isi, dev) {
        Err(t) => {
            sqlx::query("INSERT INTO surat_mati(muatan,alasan,topik) VALUES($1,$2,$3)")
                .bind(isi).bind(t.alasan()).bind(topik).execute(pool).await?;
            hitung(pool, dev, "ditolak").await
        }
        Ok(l) => {
            let v = &l.nilai;
            let s = |k: &str| v[k].as_str().map(str::to_owned);
            let ts = s("ts").and_then(|x| chrono::DateTime::parse_from_rfc3339(&x).ok()).map(|d| d.with_timezone(&chrono::Utc));
            let sinkron = v["ts_sync"].as_bool().unwrap_or(false);
            // ts_sync=false: waktu perangkat tak dipercaya, simpan NULL; waktu_terima dipakai platform.
            let ts_pakai = if sinkron { ts } else { None };
            let r = if sub == "event/alarm" {
                sqlx::query("INSERT INTO kejadian(device_id,msg_id,jenis,tingkat,synthetic,muatan) VALUES($1,$2,$3,$4,$5,$6) ON CONFLICT (device_id,msg_id) DO NOTHING")
                    .bind(dev).bind(s("msg_id")).bind(s("jenis")).bind(s("tingkat"))
                    .bind(v["synthetic"].as_bool().unwrap_or(false)).bind(v).execute(pool).await?
            } else {
                sqlx::query("INSERT INTO telemetri(device_id,msg_id,topik,schema_version,ts,ts_sync,uptime_ms,fw_version,mode,synthetic,di_luar_rentang,muatan) VALUES($1,$2,$3,$4,$5,$6,$7,$8,$9,$10,$11,$12) ON CONFLICT (device_id,msg_id) DO NOTHING")
                    .bind(dev).bind(s("msg_id")).bind(&sub).bind(s("schema_version")).bind(ts_pakai).bind(sinkron)
                    .bind(v["uptime_ms"].as_i64()).bind(s("fw_version")).bind(s("mode"))
                    .bind(v["synthetic"].as_bool().unwrap_or(false)).bind(l.di_luar_rentang).bind(v).execute(pool).await?
            };
            hitung(pool, dev, if r.rows_affected() == 0 { "duplikat" } else { "diterima" }).await
        }
    }
}

async fn hitung(pool: &sqlx::PgPool, dev: &str, kolom: &str) -> Result<(), sqlx::Error> {
    // kolom dari daftar tetap di atas, bukan input luar
    let q = format!("INSERT INTO penghitung(device_id,jam,{k}) VALUES($1,date_trunc('hour',now()),1) ON CONFLICT (device_id,jam) DO UPDATE SET {k}=penghitung.{k}+1", k = kolom);
    sqlx::query(&q).bind(dev).execute(pool).await.map(|_| ())
}
