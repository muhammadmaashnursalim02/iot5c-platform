# Ketentuan Program Firmware & Perbaikan Bug OTA — Kelas 5A Kelompok 9

**Tanggal:** 20 Desember 2026  
**Dari:** Kelas 5C — Kelompok 7 (Departemen Teknik Instrumentasi, ITS)  
- Muhammad Ma'ash Nursalim (`2042241012`) — Fokus Teknis
- Muhammad Bintang Al Ghozali (`2042241060`) — Fokus Laporan
- Felix Reinaldy Togarma (`2042241070`) — Fokus Teori

**Untuk:** Tim Kelas 5A — Kelompok 9 (`g00-b02`, Dataset 3 `ethylene_CO`, firmware Rust `esp-idf-svc` / ESP-IDF v5.3.2)  
**Dokumen Rujukan:** [`panduan_integrasi_kelas_5a.md`](panduan_integrasi_kelas_5a.md) · [`kontrak_mqtt_v1.0.md`](kontrak_mqtt_v1.0.md) · [`kontrak_ota_v1.0.md`](kontrak_ota_v1.0.md)

---

## 1. Ringkasan Bukti Kegagalan Aktual (`g00-b02` vs `g00-b01`)

Server OTA Railway Kelas 5C sudah menjalankan **`ota-ack-window-v6`** (kendali aliran *sliding window* berbasis `ota/ack`, default `jendela_ack = 4`) dan **terbukti lulus penuh pada papan pembanding 5C `g00-b01`**:
- `ota-000006`: **`CONFIRMED`** (`1005/1005` potongan, `1.2.3` slot `A` → `1.3.0-rly` slot `B`).
- `ota-000012`: **`FAILED / versi_turun`** (`0/1005` potongan — anti-downgrade aktif).
- `ota-000018` (`ota-ack-window-v6`): **`ROLLED_BACK`** (`1005/1005` potongan dalam `188,4 dtk`, `~5,6 pot/dtk`, **`0` duplikat QoS 1**).

Sebaliknya, pada papan **`g00-b02`** (`v1.0.0`, slot `A`), enam kampanye uji menghasilkan pola kegagalan yang konsisten:

| Kampanye | Tanggal / Peladen | Kondisi Awal `g00-b02` | Hasil |
|---|---|---|---|
| `ota-000011` | v5 | Online | Unduh `216/1586`, putus MQTT singkat → macet setelah reconnect (`FAILED / unduh_tidak_lengkap`). |
| `ota-000014` | v5 | Pernah reconnect | Tidak merespons `ota/offer` → tertahan `OFFERED`. |
| `ota-000015` | v5 | Tepat setelah RST | Langsung `DOWNLOADING` hingga `306/1586`, putus MQTT → berhenti permanen. |
| `ota-000017` | v6 | Reconnect otomatis pascarestart broker | Tidak merespons `ota/offer` → tertahan `OFFERED`. |
| `ota-000019` | 20 Des 2026 / v6 | `online` (`alasan_state: telemetri`, sebelum RST) | Diam di `OFFERED 0/1586` >70 dtk → dibatalkan bersih oleh server. |
| `ota-000020` | 20 Des 2026 / v6 | `online` (`alasan_state: boot`, tepat setelah RST, `jendela_ack=4`) | Merespons `DOWNLOADING` dalam `4,3 dtk`, melaju `0 → 22 → 44 → 71 → 85 → 90/1586` (puncak `4,15 pot/dtk`), putus MQTT (`offline_hilang/will`) di `t+25,7 dtk`, tersambung ulang `online/telemetri` di `t+42,8 dtk`, lalu **mandek 120 dtk di `90/1586`**. |

### Kesimpulan Diagnostik
Dari perilaku di atas serta inspeksi biner `iot5-p3-d3_v1.0.1.bin` (`1.623.792` byte, `1.586` potongan, SHA-256 `c65b1408a3f15821dc7d03b8eb3fc568aa58a9ade05a1104e4a2343ff8dbe538`), akar masalah berada di **firmware klien 5A** (modul `src/jaringan.rs` dan `src/ota.rs`):
1. Setelah MQTT putus dan tersambung kembali tanpa reboot penuh, papan berhenti menerima/memproses `ota/offer` dan tidak melanjutkan `DOWNLOADING` (diduga `subscribe` hanya saat boot pertama atau *flag*/state OTA terkunci).
2. Terdapat pesan log `"OTA queue penuh (..), potongan seq=.. dilewati"` dan pemanggilan `esp_partition_erase_range` yang berisiko memblokir *event loop* MQTT serta membuang potongan tanpa mengirim `ota/ack`.
3. Publikasi telemetri berkala yang tetap berjalan saat menulis flash memicu perebutan jalur Wi-Fi/TCP hingga broker memutus koneksi (`will`).

---

## 2. Konfigurasi Broker & Topik Resmi (`iot5/uji/{device_id}/...`)

| Parameter | Nilai |
|---|---|
| **Broker MQTT Host** | `roundhouse.proxy.rlwy.net` |
| **Port** | `43571` (TCP MQTT biasa, tanpa TLS) |
| **Tenant** | `uji` |
| **Device ID & Username** | `g00-b02` *(papan 1)* / `g00-b03` *(papan 2 untuk `T-STA-03`)* |
| **Password MQTT** | `<SANDI_PERANGKAT_5A>` *(dikirim terpisah via chat pribadi — jangan di-commit ke Git)* |
| **Dasbor Pemantauan** | `https://iot5c-platform-production.up.railway.app` |

### Daftar Topik Wajib

| Topik | Arah | QoS | Retained | Keterangan |
|---|---|---|---|---|
| `iot5/uji/{device_id}/ota/offer` | **Subscribe** (5C → 5A) | `1` | Tidak | Manifes pembaruan firmware dari server |
| `iot5/uji/{device_id}/ota/chunk` | **Subscribe** (5C → 5A) | `1` | Tidak | Potongan Base64 biner `.bin` + `chunk_sha256` |
| `iot5/uji/{device_id}/state/online` | **Publish** (5A → 5C) | `1` | **Ya** | Status `online`/`offline` + **LWT** (`alasan: "will"`) |
| `iot5/uji/{device_id}/ota/status` | **Publish** (5A → 5C) | `1` | Tidak | Transisi keadaan OTA |
| `iot5/uji/{device_id}/ota/ack` | **Publish** (5A → 5C) | `1` | Tidak | Konfirmasi tiap potongan `ota/chunk` |
| `iot5/uji/{device_id}/telemetry/inference` | **Publish** (5A → 5C) | `1` | Tidak | Hasil inferensi TinyML (`mode: "live"` untuk `I1`/`I2`) |
| `iot5/uji/{device_id}/telemetry/raw` | **Publish** (5A → 5C) | `0` | Tidak | Pembacaan ADC sensor gas |
| `iot5/uji/{device_id}/telemetry/health` | **Publish** (5A → 5C) | `1` | Tidak | Heap, RSSI, `reconnect_count`, `slot_aktif` |
| `iot5/uji/{device_id}/event/alarm` | **Publish** (5A → 5C) | `1` | Tidak | Alarm ambang gas / kesalahan |

> **Aturan ACL & Validasi (`V5`):** `username` MQTT, segmen `{device_id}` di topik, dan medan `"device_id"` di dalam JSON **wajib identik**.

---

## 3. Tujuh Ketentuan Wajib Program Firmware 5A (Checklist Perbaikan)

### K1 — Re-subscribe OTA di **setiap** event `Connected`
- **Jangan** memanggil `subscribe` hanya sekali saat inisialisasi boot.
- Di setiap kejadian `EventPayload::Connected` (baik boot pertama maupun sambung ulang otomatis):
  1. `subscribe("iot5/uji/g00-b02/ota/offer", QoS::AtLeastOnce)`
  2. `subscribe("iot5/uji/g00-b02/ota/chunk", QoS::AtLeastOnce)`
  3. Publish `state/online` (`retain = true`, `status: "online"`, `alasan: "boot"` saat boot pertama atau `"reconnect"` saat sambung ulang).
- Daftarkan LWT pada `state/online` dengan `QoS::AtLeastOnce`, `retain = true`, `status: "offline"`, `alasan: "will"`.

### K2 — Pertahankan sesi `DOWNLOADING` saat putus sementara
- Saat terjadi event `Disconnected`, **jangan** memanggil `esp_ota_abort()` dan **jangan** menghapus state sesi OTA yang sedang aktif.
- Setelah tersambung ulang, bila masih datang `ota/chunk` dengan `campaign_id` yang sama, lanjutkan penulisan berdasarkan offset `seq * chunk_size_byte`.
- Server `ota-ack-window-v6` otomatis menunggu hingga `90 s` lalu mengirim ulang potongan yang belum di-ACK begitu papan online lagi.
- Panggil `esp_ota_abort()` dan bersihkan *flag* sesi OTA **hanya** saat status terminal (`CONFIRMED`, `FAILED`, `ROLLED_BACK`) atau saat tidak ada potongan baru melewati `timeout_unduh_s`.

### K3 — Jangan blokir task MQTT & jangan buang potongan diam-diam (`ota-ack-window-v6`)
- Pindahkan operasi lambat (`esp_partition_erase_range`, `esp_ota_begin`, `esp_ota_write_with_offset`, `esp_ota_end`) ke **worker task terpisah** dengan kapasitas antrean minimal `8–16` item (atau gunakan *bounded channel* yang memblokir seperlunya / `jendela_ack=1` saat debug) — **jangan** membuang potongan dengan log `"OTA queue penuh ... dilewati"` tanpa mengirim ACK.
- **Kontrak wajib `ota-ack-window-v6`:** setiap `ota/chunk` sah yang sudah diproses **wajib dibalas tepat 1 `ota/ack`** (`ok: true`), **termasuk potongan duplikat** (`seq` yang sudah pernah ditulis sebelumnya).
  - Mengapa? Karena server hanya mengirim maksimal `jendela_ack` (default `4`) potongan yang belum di-ACK. Jika 1 potongan dibuang tanpa ACK, jendela akan berhenti bergerak selamanya.
- Jangan menghapus seluruh partisi OTA secara sinkron di dalam *callback* event MQTT (`esp_partition_erase_range` memakan ~10–18 dtk di ESP32 dan bisa memutus keepalive TCP!). Lakukan *erase* per sektor atau di worker task sembari menjaga *keepalive*.

### K4 — Jeda publikasi telemetri berkala selama `DOWNLOADING`
- Saat `ota_aktif == true` (sejak menerima `ota/offer` yang valid sampai selesai `CONFIRMED`/`FAILED`/`ROLLED_BACK`), **jeda pengiriman telemetri periodik** (`telemetry/inference`, `telemetry/raw`, `telemetry/health`).
- Ini mencegah perebutan antrean TCP/Wi-Fi dan SPI flash yang sebelumnya membuat koneksi `g00-b02` putus pada `t+25,7 dtk` di `ota-000020`.
- Lanjutkan kembali telemetri normal segera setelah OTA selesai atau dibatalkan.

### K5 — Buffer MQTT, Keepalive, & Ukuran Payload
- Atur buffer RX dan TX MQTT minimal **`4096` byte** (`buffer_size = 4096`, `out_buffer_size = 4096`). Satu potongan `1024` byte setelah Base64 + JSON berukuran ~`1,5 kB`.
- Atur `keep_alive_interval` pada **`25–30` detik**.
- Seluruh payload JSON publikasi wajib **UTF-8 sah dan ≤ `4096` byte** (batas validasi `V1`/`V6`).

### K6 — Penulisan Idempoten, Verifikasi Hash, & Anti-Downgrade
- Saat menerima `ota/offer`:
  1. Kirim `ota/status` dengan `state: "OFFERED"`.
  2. Jika `allow_downgrade == false && fw_version_code <= CURRENT_FW_VERSION_CODE`: tolak segera dengan `ota/status` `state: "FAILED"`, `alasan: "versi_turun"` (jangan mulai erase/download).
  3. Pastikan `fw_version_code >= min_fw_version_code` dan `fw_size_byte <= ukuran_partisi_pasif`.
- Saat menerima `ota/chunk`:
  1. Decode Base64 `data` → cocokkan SHA-256 biner mentah terhadap `chunk_sha256`.
  2. Tulis idempoten di offset `seq * chunk_size_byte` memakai `esp_ota_write_with_offset` (menangani retry/out-of-order dengan aman).
  3. Kirim `ota/ack` dengan `ok: true` (atau `ok: false` + `error` bila hash potongan gagal).
- Setelah seluruh potongan `0 .. chunk_count - 1` diterima:
  1. Kirim `VERIFYING`, hitung SHA-256 total isi partisi pasif, cocokkan dengan `fw_sha256` (jika tidak cocok → `FAILED` + `alasan: "hash_tidak_cocok"`).
  2. Jika cocok → `READY_TO_BOOT` → `REBOOTING` → `esp_ota_set_boot_partition` → reboot.

### K7 — Siklus `SELF_TEST` (3 Syarat) & Rollback (`I4`)
- Setelah reboot pada partisi baru (`ESP_OTA_IMG_PENDING_VERIFY`):
  1. Kirim `ota/status` dengan `state: "SELF_TEST"`.
  2. Verifikasi 3 syarat minimum:
     - Wi-Fi & MQTT terhubung serta berhasil mem-publish pesan.
     - Pembacaan sensor/ADC wajar (atau mode uji terverifikasi).
     - Inferensi vektor acuan TinyML tertanam menghasilkan keluaran sesuai & heap/watchdog sehat.
  3. **Bila lulus semua:** panggil `esp_ota_mark_app_valid_cancel_rollback()`, kirim `CONFIRMED` (`alasan: null`), dan kirim `state/online` dengan `fw_version` dan `slot_aktif` baru (`B`).
  4. **Bila salah satu gagal / timeout:** kirim `FAILED` atau `ROLLED_BACK` dengan `alasan: "self_test_gagal"` (atau `"self_test_timeout"`), panggil `esp_ota_mark_app_invalid_rollback_and_reboot()`, lalu setelah boot kembali di slot lama (`A`) kirim `ROLLED_BACK` dengan `alasan: "rollback_selesai"`.

---

## 4. Contoh Pola Implementasi Konkret (Rust `esp-idf-svc` & Catatan C/Arduino)

### A. Rust `esp-idf-svc` (`src/jaringan.rs` & `src/ota.rs`)

> Sesuaikan nama struct/error dengan kode 5A; inti polanya adalah **re-subscribe di setiap `Connected`**, **tidak abort saat `Disconnected`**, **queue OTA tanpa drop diam-diam**, dan **jeda telemetri saat `ota_aktif`**.

```rust
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use esp_idf_svc::mqtt::client::{
    EspMqttClient, EventPayload, MqttClientConfiguration, QoS,
};
use esp_idf_svc::mqtt::client::LwtConfiguration;

// 1. Konfigurasi MQTT (K5 + LWT K1)
let lwt_topic = format!("iot5/uji/{device_id}/state/online");
let lwt_payload = format!(
    r#"{{"schema_version":"1.0","device_id":"{device_id}","msg_id":"{device_id}-lwt","ts":"2026-12-20T00:00:00Z","ts_sync":false,"uptime_ms":0,"fw_version":"{fw_version}","mode":"live","synthetic":false,"status":"offline","alasan":"will","slot_aktif":"{slot}"}}"#
);

let mqtt_cfg = MqttClientConfiguration {
    client_id: Some(device_id),
    username: Some(device_id),
    password: Some(mqtt_pass), // dari config/env, jangan hardcode di git
    keep_alive_interval: Some(std::time::Duration::from_secs(25)),
    buffer_size: 4096,
    out_buffer_size: 4096,
    disable_clean_session: false, // aman karena re-subscribe dilakukan tiap Connected
    lwt: Some(LwtConfiguration {
        topic: &lwt_topic,
        payload: lwt_payload.as_bytes(),
        qos: QoS::AtLeastOnce,
        retain: true,
    }),
    ..Default::default()
};

// 2. Callback event MQTT (K1 & K2)
let already_connected = Arc::new(AtomicBool::new(false));
let ota_active = Arc::new(AtomicBool::new(false));

let (mut client, mut connection) = EspMqttClient::new(&broker_url, &mqtt_cfg)?;
// Jalankan connection.next() di thread terpisah; setiap Connected WAJIB subscribe ulang:
loop {
    match connection.next() {
        Ok(event) => match event.payload() {
            EventPayload::Connected(_) => {
                // K1: WAJIB di SETIAP connect/reconnect (bukan hanya boot pertama!)
                let t_offer = format!("iot5/uji/{device_id}/ota/offer");
                let t_chunk = format!("iot5/uji/{device_id}/ota/chunk");
                let _ = client.subscribe(&t_offer, QoS::AtLeastOnce);
                let _ = client.subscribe(&t_chunk, QoS::AtLeastOnce);

                let alasan = if already_connected.swap(true, Ordering::SeqCst) {
                    "reconnect"
                } else {
                    "boot"
                };
                publish_state_online(&mut client, device_id, fw_version, slot, "online", alasan);
                // Bila baru boot di partisi PENDING_VERIFY, jalankan SELF_TEST sekali di worker task.
            }
            EventPayload::Disconnected => {
                // K2: JANGAN panggil esp_ota_abort() dan JANGAN reset ota_active di sini!
                // Biarkan sesi DOWNLOADING bertahan untuk campaign_id yang sama.
                log::warn!("MQTT terputus; mempertahankan sesi OTA jika aktif");
            }
            EventPayload::Received { topic: Some(topic), data, .. } => {
                // K3: Jangan erase/tulis flash di thread event MQTT ini.
                // Kirim ke channel worker task OTA (kapasitas >= 16 atau kirim sinkron dengan send(), BUKAN try_send() yang drop!).
                if topic.ends_with("/ota/offer") || topic.ends_with("/ota/chunk") {
                    ota_tx.send(OtaMsg::from_raw(topic, data)).ok();
                }
            }
            _ => {}
        },
        Err(e) => {
            log::error!("MQTT event error: {:?}", e);
            std::thread::sleep(std::time::Duration::from_millis(500));
        }
    }
}
```

```rust
// 3. Di worker task OTA (src/ota.rs) — K3, K4, K6:
// - Gunakan channel berkapasitas 16 dan `ota_tx.send(...)` agar tidak pernah drop diam-diam.
// - Saat menerima chunk:
//   a) Decode base64 & validasi chunk_sha256.
//   b) Jika seq SUDAH pernah ditulis (bitmap/bitset), JANGAN skip ACK!
//      Langsung kirim ota/ack (ok: true) agar jendela ACK server v6 terus maju.
//   c) Jika seq belum pernah ditulis: tulis dengan esp_ota_write_with_offset(handle, data, seq * chunk_size),
//      tandai bitmap, lalu kirim ota/ack (ok: true).
//   d) Set ota_active.store(true, Ordering::SeqCst) selama DOWNLOADING;
//      kembalikan ke false hanya saat CONFIRMED / FAILED / ROLLED_BACK / timeout_unduh_s.

// 4. Di loop telemetri berkala — K4:
if ota_active.load(Ordering::SeqCst) {
    // Jeda pengiriman telemetri selama unduhan OTA agar Wi-Fi/TCP tidak macet.
    std::thread::sleep(std::time::Duration::from_millis(500));
    continue;
}
```

### B. Ringkasan Padanan C / ESP-IDF / Arduino
- **ESP-IDF (`esp_mqtt_client`):** panggil `esp_mqtt_client_subscribe` untuk `ota/offer` dan `ota/chunk` (QoS 1) di dalam `case MQTT_EVENT_CONNECTED:`, dan biarkan `case MQTT_EVENT_DISCONNECTED:` tidak memanggil `esp_ota_abort()`. Lihat referensi aktif 5C di [`../alat/firmware_uji_5c/firmware_uji_5c.ino`](../alat/firmware_uji_5c/firmware_uji_5c.ino).
- **Arduino (`PubSubClient`):** panggil `mqtt.setBufferSize(4096)` di `setup()`, dan letakkan kedua `mqtt.subscribe(..., 1)` + publish `state/online` (`"boot"` / `"reconnect"`) di dalam fungsi `hubungkanMqtt()` yang dipakai baik saat boot maupun reconnect.

---

## 5. Skema Payload JSON Utama (Ringkas)

Setiap pesan publikasi **wajib** memuat 9 medan global: `schema_version` (`"1.0"`), `device_id`, `msg_id`, `ts` (ISO-8601 UTC), `ts_sync` (bool), `uptime_ms` (int), `fw_version` (string), `mode` (`"live"` atau `"replay"`), `synthetic` (`false`).

### A. `ota/ack` (`iot5/uji/g00-b02/ota/ack`, QoS 1)
```json
{
  "schema_version": "1.0",
  "device_id": "g00-b02",
  "msg_id": "g00-b02-b1-ack-42",
  "ts": "2026-12-20T12:00:10Z",
  "ts_sync": true,
  "uptime_ms": 54200,
  "fw_version": "1.0.0",
  "mode": "live",
  "synthetic": false,
  "campaign_id": "ota-000021",
  "seq": 42,
  "ok": true,
  "error": null
}
```
*(Wajib dikirim untuk **setiap** potongan sah, termasuk duplikat.)*

### B. `ota/status` (`iot5/uji/g00-b02/ota/status`, QoS 1)
```json
{
  "schema_version": "1.0",
  "device_id": "g00-b02",
  "msg_id": "g00-b02-b1-ost-2",
  "ts": "2026-12-20T12:00:05Z",
  "ts_sync": true,
  "uptime_ms": 49200,
  "fw_version": "1.0.0",
  "mode": "live",
  "synthetic": false,
  "campaign_id": "ota-000021",
  "state": "DOWNLOADING",
  "progress_pct": 12.5,
  "chunks_received": 198,
  "chunks_total": 1586,
  "alasan": null,
  "slot_aktif": "A"
}
```
*(Nilai `state` valid: `IDLE`, `OFFERED`, `DOWNLOADING`, `VERIFYING`, `READY_TO_BOOT`, `REBOOTING`, `SELF_TEST`, `CONFIRMED`, `FAILED`, `ROLLED_BACK`. Nilai `alasan` gagal umum: `versi_turun`, `hash_tidak_cocok`, `unduh_tidak_lengkap`, `self_test_gagal`, `self_test_timeout`, `rollback_selesai`.)*

### C. `state/online` (`iot5/uji/g00-b02/state/online`, QoS 1, `retain: true`)
```json
{
  "schema_version": "1.0",
  "device_id": "g00-b02",
  "msg_id": "g00-b02-b1-st-2",
  "ts": "2026-12-20T12:01:00Z",
  "ts_sync": true,
  "uptime_ms": 104200,
  "fw_version": "1.0.0",
  "mode": "live",
  "synthetic": false,
  "status": "online",
  "alasan": "reconnect",
  "slot_aktif": "A"
}
```

### D. `telemetry/inference` (`iot5/uji/g00-b02/telemetry/inference`, QoS 1)
Untuk pemenuhan penuh `I1`/`I2` (dan `T-STA-03`), kirim **`mode: "live"`** dengan `synthetic: false` dan `ts_sync: true` saat memakai sensor ADC nyata (jika masih pengujian replay dataset, tetap isi `"mode": "replay"` secara jujur). Contoh struktur ada di [`panduan_integrasi_kelas_5a.md`](panduan_integrasi_kelas_5a.md#2-iot5ujig00-b02telemetryinference-qos-1-retained--false).

---

## 6. Uji Mandiri oleh Tim 5A Sebelum Uji Gabungan

Sebelum mengirim ulang file `.bin` ke Kelas 5C, jalankan 3 pemeriksaan cepat ini:

1. **Uji Reconnect Tanpa RST (WAJIB):**
   - Biarkan `g00-b02` menyala dan mengirim telemetri ke `roundhouse.proxy.rlwy.net:43571`.
   - Matikan hotspot Wi-Fi sekitar **25–30 detik**, lalu nyalakan kembali (jangan tekan tombol RST!).
   - **Kriteria lulus:** di Serial Monitor terlihat `subscribe` ulang `ota/offer` & `ota/chunk` (QoS 1), dan di Dasbor Panel D1 status `g00-b02` kembali `online` dengan **`alasan_state = reconnect`**. Saat kampanye OTA dikirim, papan langsung masuk `DOWNLOADING` tanpa RST.
2. **Uji Jeda Telemetri & Nol Drop ACK:**
   - Saat `DOWNLOADING` berlangsung, pastikan di Serial Monitor **tidak ada** pesan `"OTA queue penuh ... dilewati"`, telemetri periodik berhenti sementara, dan tiap `ota/chunk` diikuti publish `ota/ack` (`ok: true`).
   - Pastikan telemetri otomatis aktif kembali setelah `CONFIRMED`, `FAILED`, atau `ROLLED_BACK`.
3. **Siapkan Dua File Biner `.bin` untuk `I3` & `I4`:**
   - **Biner 1 (Uji `I3` Sukses):** versi naik sehat, mis. `v1.0.1` (`fw_version_code = 10001`), lulus `SELF_TEST` → target akhir **`CONFIRMED`** di slot `B`.
   - **Biner 2 (Uji `I4` Rollback):** versi naik sengaja gagal `SELF_TEST`, mis. `v1.0.2-fail` (`fw_version_code = 10002`) → target akhir **`ROLLED_BACK`** kembali ke slot semula.
   - *(Opsional uji anti-downgrade `I4`: memakai ulang Biner versi ≤ berjalan dengan `allow_downgrade = false` → target **`FAILED / versi_turun`**, `0` potongan terkirim.)*
