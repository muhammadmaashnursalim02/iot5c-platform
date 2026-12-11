//! Validasi deklaratif V1-V6, V8 berbasis berkas platform/skema/muatan_v1.0.json.
//! V7 (duplikat) ditegakkan oleh batasan UNIQUE(device_id, msg_id) di PostgreSQL.
use serde_json::Value;

const SKEMA_BAWAAN: &str = include_str!("../../skema/muatan_v1.0.json");

#[derive(Debug, PartialEq)]
pub enum Tolak {
    JsonTidakSah,
    VersiTidakDikenal,
    MedanHilang(String),
    TipeSalah(String),
    IdTidakCocok,
    TerlaluBesar,
}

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

pub struct Lolos {
    pub nilai: Value,
    pub di_luar_rentang: bool,
}

pub struct Skema {
    akar: Value,
    maks_byte: usize,
    versi_dikenal: Vec<String>,
}

impl Skema {
    pub fn dari_str(teks: &str) -> Result<Self, String> {
        let akar: Value = serde_json::from_str(teks).map_err(|e| e.to_string())?;
        let maks_byte = akar["ukuran_maks_byte"].as_u64().unwrap_or(4096) as usize;
        let versi_dikenal = akar["versi_dikenal"]
            .as_array()
            .map(|a| a.iter().filter_map(|x| x.as_str().map(str::to_owned)).collect())
            .unwrap_or_else(|| vec!["1.0".into()]);
        Ok(Self { akar, maks_byte, versi_dikenal })
    }

    pub fn baku() -> Self {
        Self::dari_str(SKEMA_BAWAAN).expect("muatan_v1.0.json sah")
    }

    pub fn versi_utama(&self) -> &str {
        self.versi_dikenal.first().map(|s| s.as_str()).unwrap_or("1.0")
    }

    pub fn periksa(&self, mentah: &[u8], id_topik: &str, subtopik: &str) -> Result<Lolos, Tolak> {
        if mentah.len() > self.maks_byte {
            return Err(Tolak::TerlaluBesar);
        }
        let v: Value = serde_json::from_slice(mentah).map_err(|_| Tolak::JsonTidakSah)?;
        if !v.is_object() {
            return Err(Tolak::JsonTidakSah);
        }
        match v.get("schema_version") {
            None => return Err(Tolak::MedanHilang("schema_version".into())),
            Some(sv) => match sv.as_str() {
                None => return Err(Tolak::TipeSalah("schema_version".into())),
                Some(s) if self.versi_dikenal.iter().any(|x| x == s) => {}
                Some(_) => return Err(Tolak::VersiTidakDikenal),
            },
        }
        periksa_blok(&v, &self.akar)?;
        if let Some(sub) = self.akar.get("per_topik").and_then(|p| p.get(subtopik)) {
            periksa_blok(&v, sub)?;
        }
        if v["device_id"].as_str() != Some(id_topik) {
            return Err(Tolak::IdTidakCocok);
        }
        let di_luar_rentang = luar_rentang(&v, &self.akar["rentang_v8"]);
        Ok(Lolos { nilai: v, di_luar_rentang })
    }
}

fn periksa_blok(v: &Value, blok: &Value) -> Result<(), Tolak> {
    if let Some(req) = blok.get("required").and_then(|r| r.as_array()) {
        for m in req.iter().filter_map(|x| x.as_str()) {
            if v.get(m).is_none() {
                return Err(Tolak::MedanHilang(m.into()));
            }
        }
    }
    if let Some(props) = blok.get("properties").and_then(|p| p.as_object()) {
        for (nama, aturan) in props {
            if let Some(val) = v.get(nama) {
                if !cocok_aturan(val, aturan) {
                    return Err(Tolak::TipeSalah(nama.clone()));
                }
            }
        }
    }
    Ok(())
}

fn cocok_aturan(val: &Value, aturan: &Value) -> bool {
    if let Some(tipe) = aturan.get("type").and_then(|t| t.as_str()) {
        let ok = match tipe {
            "string" => val.is_string(),
            "boolean" => val.is_boolean(),
            "integer" => val.is_i64() || val.is_u64(),
            "number" => val.is_number(),
            "array" => val.is_array(),
            "object" => val.is_object(),
            _ => true,
        };
        if !ok {
            return false;
        }
    }
    if let Some(min_len) = aturan.get("minLength").and_then(|m| m.as_u64()) {
        if val.as_str().map(|s| (s.len() as u64) < min_len).unwrap_or(false) {
            return false;
        }
    }
    if let Some(min_v) = aturan.get("minimum").and_then(|m| m.as_i64()) {
        if val.as_i64().map(|n| n < min_v).unwrap_or(false) {
            return false;
        }
    }
    if let Some(en) = aturan.get("enum").and_then(|e| e.as_array()) {
        if !en.iter().any(|e| e == val) {
            return false;
        }
    }
    true
}

fn dalam(x: f64, batas: &Value) -> bool {
    match batas.as_array() {
        Some(a) if a.len() == 2 => {
            let (lo, hi) = (a[0].as_f64().unwrap_or(f64::MIN), a[1].as_f64().unwrap_or(f64::MAX));
            (lo..=hi).contains(&x)
        }
        _ => true,
    }
}

fn luar_rentang(v: &Value, r: &Value) -> bool {
    if let Some(a) = v.get("skor").and_then(|x| x.as_array()) {
        if a.iter().filter_map(|x| x.as_f64()).any(|x| !dalam(x, &r["skor_elemen"])) {
            return true;
        }
    }
    if let Some(min_l) = r.get("latensi_inferensi_us_min").and_then(|x| x.as_f64()) {
        if v.get("latensi_inferensi_us").and_then(|x| x.as_f64()).map(|l| l < min_l).unwrap_or(false) {
            return true;
        }
    }
    for k in ["rssi_dbm", "kelembapan_rh", "suhu_c"] {
        if let Some(x) = v.get(k).and_then(|n| n.as_f64()) {
            if !dalam(x, &r[k]) {
                return true;
            }
        }
    }
    false
}

/// Pemetaan A.3.5 & Bagian 9.4 ke tiga keadaan perangkat di tabel perangkat.
pub fn keadaan_dari_state(v: &Value) -> (&'static str, String) {
    let status = v.get("status").and_then(|x| x.as_str()).unwrap_or("offline");
    let alasan = v.get("alasan").and_then(|x| x.as_str()).unwrap_or("unknown");
    let keadaan = match (status, alasan) {
        ("online", _) => "online",
        ("offline", "shutdown") => "offline_pemberitahuan",
        _ => "offline_hilang",
    };
    (keadaan, alasan.to_string())
}

#[cfg(test)]
mod uji {
    use super::*;
    fn ok() -> String {
        r#"{"schema_version":"1.0","device_id":"d1","msg_id":"m1","ts":"2027-01-15T08:30:00Z","ts_sync":true,"uptime_ms":0,"fw_version":"1.0.0","mode":"live","synthetic":false,"model_id":"P2","tugas":"klasifikasi","latensi_inferensi_us":120}"#.into()
    }
    #[test] fn lolos() { assert!(Skema::baku().periksa(ok().as_bytes(), "d1", "telemetry/inference").is_ok()); }
    #[test] fn v1() { assert_eq!(Skema::baku().periksa(b"{rusak", "d1", "telemetry/inference").err(), Some(Tolak::JsonTidakSah)); }
    #[test] fn v2() { let s = ok().replace("\"1.0\"", "\"9.9\""); assert_eq!(Skema::baku().periksa(s.as_bytes(), "d1", "telemetry/inference").err(), Some(Tolak::VersiTidakDikenal)); }
    #[test] fn v3() { let s = ok().replace("\"msg_id\":\"m1\",", ""); assert_eq!(Skema::baku().periksa(s.as_bytes(), "d1", "telemetry/inference").err(), Some(Tolak::MedanHilang("msg_id".into()))); }
    #[test] fn v3_subtopik() {
        let dasar = r#"{"schema_version":"1.0","device_id":"d1","msg_id":"m1","ts":"2027-01-15T08:30:00Z","ts_sync":true,"uptime_ms":0,"fw_version":"1.0.0","mode":"live","synthetic":false}"#;
        assert_eq!(Skema::baku().periksa(dasar.as_bytes(), "d1", "state/online").err(), Some(Tolak::MedanHilang("status".into())));
    }
    #[test] fn v4() { let s = ok().replace("\"ts_sync\":true", "\"ts_sync\":\"ya\""); assert_eq!(Skema::baku().periksa(s.as_bytes(), "d1", "telemetry/inference").err(), Some(Tolak::TipeSalah("ts_sync".into()))); }
    #[test] fn v5() { assert_eq!(Skema::baku().periksa(ok().as_bytes(), "d2", "telemetry/inference").err(), Some(Tolak::IdTidakCocok)); }
    #[test] fn v6() { let s = vec![b' '; 5000]; assert_eq!(Skema::baku().periksa(&s, "d1", "telemetry/inference").err(), Some(Tolak::TerlaluBesar)); }
    #[test] fn v8() { let s = ok().replace("}", ",\"skor\":[2.0]}"); assert!(Skema::baku().periksa(s.as_bytes(), "d1", "telemetry/inference").unwrap().di_luar_rentang); }
    #[test] fn tiga_keadaan() {
        let on: Value = serde_json::from_str(r#"{"status":"online","alasan":"boot"}"#).unwrap();
        let sd: Value = serde_json::from_str(r#"{"status":"offline","alasan":"shutdown"}"#).unwrap();
        let wl: Value = serde_json::from_str(r#"{"status":"offline","alasan":"will"}"#).unwrap();
        assert_eq!(keadaan_dari_state(&on).0, "online");
        assert_eq!(keadaan_dari_state(&sd).0, "offline_pemberitahuan");
        assert_eq!(keadaan_dari_state(&wl).0, "offline_hilang");
    }
}
