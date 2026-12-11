//! Validasi V1-V6, V8. V5 (id cocok topik) butuh id dari topik. V7 ditangani DB (UNIQUE).
use serde_json::Value;

pub const MAKS_BYTE: usize = 4096;
pub const VERSI_DIKENAL: &[&str] = &["1.0"];
const WAJIB: &[(&str, char)] = &[
    ("schema_version", 's'), ("device_id", 's'), ("msg_id", 's'), ("ts", 's'),
    ("ts_sync", 'b'), ("uptime_ms", 'i'), ("fw_version", 's'), ("mode", 's'), ("synthetic", 'b'),
];

#[derive(Debug, PartialEq)]
pub enum Tolak { JsonTidakSah, VersiTidakDikenal, MedanHilang(String), TipeSalah(String), IdTidakCocok, TerlaluBesar }

impl Tolak {
    pub fn alasan(&self) -> String {
        match self {
            Tolak::JsonTidakSah => "json_tidak_sah".into(),
            Tolak::VersiTidakDikenal => "versi_tidak_dikenal".into(),
            Tolak::MedanHilang(m) => format!("medan_hilang:{m}"),
            Tolak::TipeSalah(m) => format!("tipe_salah:{m}"),
            Tolak::IdTidakCocok => "id_tidak_cocok".into(),
            Tolak::TerlaluBesar => "terlalu_besar".into(),
        }
    }
}

pub struct Lolos { pub nilai: Value, pub di_luar_rentang: bool }

fn cocok(v: &Value, t: char) -> bool {
    match t { 's' => v.is_string(), 'b' => v.is_boolean(), 'i' => v.is_u64() || v.is_i64(), _ => false }
}

/// Rentang V8 minimal: skor di [0,1], latensi >= 0, rssi di [-120,0]. Disesuaikan saat kontrak beku.
fn luar_rentang(v: &Value) -> bool {
    if let Some(a) = v.get("skor").and_then(|x| x.as_array()) {
        if a.iter().filter_map(|x| x.as_f64()).any(|x| !(0.0..=1.0).contains(&x)) { return true; }
    }
    if let Some(l) = v.get("latensi_inferensi_us").and_then(|x| x.as_i64()) { if l < 0 { return true; } }
    if let Some(r) = v.get("rssi_dbm").and_then(|x| x.as_i64()) { if !(-120..=0).contains(&r) { return true; } }
    false
}

pub fn periksa(mentah: &[u8], id_topik: &str) -> Result<Lolos, Tolak> {
    if mentah.len() > MAKS_BYTE { return Err(Tolak::TerlaluBesar); }
    let v: Value = serde_json::from_slice(mentah).map_err(|_| Tolak::JsonTidakSah)?;
    if !v.is_object() { return Err(Tolak::JsonTidakSah); }
    match v.get("schema_version").and_then(|x| x.as_str()) {
        Some(s) if VERSI_DIKENAL.contains(&s) => {}
        Some(_) => return Err(Tolak::VersiTidakDikenal),
        None => return Err(Tolak::MedanHilang("schema_version".into())),
    }
    for (k, t) in WAJIB {
        match v.get(*k) {
            None => return Err(Tolak::MedanHilang((*k).into())),
            Some(x) if !cocok(x, *t) => return Err(Tolak::TipeSalah((*k).into())),
            _ => {}
        }
    }
    if v["device_id"].as_str() != Some(id_topik) { return Err(Tolak::IdTidakCocok); }
    let di_luar_rentang = luar_rentang(&v);
    Ok(Lolos { nilai: v, di_luar_rentang })
}

#[cfg(test)]
mod uji {
    use super::*;
    fn ok() -> String { r#"{"schema_version":"1.0","device_id":"d1","msg_id":"m1","ts":"2027-01-15T08:30:00Z","ts_sync":true,"uptime_ms":0,"fw_version":"0.0.0","mode":"live","synthetic":false}"#.into() }
    #[test] fn lolos() { assert!(periksa(ok().as_bytes(), "d1").is_ok()); }
    #[test] fn v1() { assert_eq!(periksa(b"{rusak", "d1").err(), Some(Tolak::JsonTidakSah)); }
    #[test] fn v2() { let s = ok().replace("\"1.0\"", "\"9.9\""); assert_eq!(periksa(s.as_bytes(), "d1").err(), Some(Tolak::VersiTidakDikenal)); }
    #[test] fn v3() { let s = ok().replace("\"msg_id\":\"m1\",", ""); assert_eq!(periksa(s.as_bytes(), "d1").err(), Some(Tolak::MedanHilang("msg_id".into()))); }
    #[test] fn v4() { let s = ok().replace("\"ts_sync\":true", "\"ts_sync\":\"ya\""); assert_eq!(periksa(s.as_bytes(), "d1").err(), Some(Tolak::TipeSalah("ts_sync".into()))); }
    #[test] fn v5() { assert_eq!(periksa(ok().as_bytes(), "d2").err(), Some(Tolak::IdTidakCocok)); }
    #[test] fn v6() { let s = vec![b' '; 5000]; assert_eq!(periksa(&s, "d1").err(), Some(Tolak::TerlaluBesar)); }
    #[test] fn v8() { let s = ok().replace("}", ",\"skor\":[2.0]}"); assert!(periksa(s.as_bytes(), "d1").unwrap().di_luar_rentang); }
}
