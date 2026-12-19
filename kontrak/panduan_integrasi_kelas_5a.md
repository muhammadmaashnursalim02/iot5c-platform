# Panduan Koneksi & Integrasi Platform IoT Kelas 5C (Untuk Tim Kelas 5A)

**Tanggal:** 18 Desember 2026

**Mitra Platform (Kelas 5C — Kelompok 7):**
- Muhammad Ma'ash Nursalim (`2042241012`) — Fokus Teknis
- Muhammad Bintang Al Ghozali (`2042241060`) — Fokus Laporan
- Felix Reinaldy Togarma (`2042241070`) — Fokus Teori

**Dokumen Kontrak Rujukan Lengkap:**
- Topik & Muatan MQTT (Lampiran A): [`kontrak_mqtt_v1.0.md`](kontrak_mqtt_v1.0.md)
- Manifes & Protokol OTA (Lampiran B): [`kontrak_ota_v1.0.md`](kontrak_ota_v1.0.md)

---

## 1. Parameter Koneksi Broker MQTT & Dasbor Web

Platform 5C sudah aktif secara daring di Railway (Mosquitto + Layanan *Ingestion* Rust + PostgreSQL 16 + Dasbor Web & Server OTA).

| Parameter | Nilai |
|---|---|
| **Broker MQTT Host** | `roundhouse.proxy.rlwy.net` |
| **Broker MQTT Port** | `43571` |
| **URI Broker** | `mqtt://roundhouse.proxy.rlwy.net:43571` |
| **Protokol Transport** | MQTT v3.1.1 / v5.0 over TCP biasa *(tanpa TLS)* |
| **Autentikasi Broker** | `allow_anonymous false` — **wajib** `username` dan `password` |
| **Tenant (`{tenant}`)** | `uji` *(nilai pengujian saat ini; dapat diselaraskan ke kode tenant resmi dosen saat pembekuan M2)* |
| **Dasbor Web Pemantauan** | `https://iot5c-platform-production.up.railway.app` |

### Pembagian Akun Perangkat untuk Kelas 5A

| Perangkat | `username` MQTT / `{device_id}` | `password` MQTT | Keterangan Penggunaan |
|---|---|---|---|
| **Papan 1 Kelas 5A** | `g00-b02` | `<DIKIRIM_TERPISAH_VIA_CHAT_PRIVAT>` | Papan fisik pertama Kelas 5A *(wajib pakai ID ini agar tidak bentrok)* |
| **Papan 2 Kelas 5A** | `g00-b03` | `<DIKIRIM_TERPISAH_VIA_CHAT_PRIVAT>` | Papan fisik kedua Kelas 5A *(diperlukan minimal 2 papan ber-firmware identik untuk uji hipotesis `T-STA-03`)* |
| *(Pembanding 5C)* | `g00-b01` | *(khusus tim 5C)* | Sedang dipakai papan uji ESP32-S3 Kelompok 7 — **jangan digunakan oleh 5A** |

> **Aturan Keras ACL Mosquitto (`broker/acl.conf`):**
> 1. `username` MQTT saat koneksi **wajib sama persis** dengan segmen `{device_id}` pada topik dan medan `"device_id"` di dalam JSON (`id_tidak_cocok` akan ditolak).
> 2. Perangkat hanya boleh `write` ke topik miliknya sendiri (`telemetry/#`, `event/#`, `ota/status`, `ota/ack`, `state/online`), serta hanya boleh `read` (subscribe) ke `ota/offer` dan `ota/chunk` miliknya.

---

## 2. Daftar 9 Topik Resmi (`iot5/uji/{device_id}/...`)

Seluruh komunikasi wajib memakai pola 5 segmen: `iot5/{tenant}/{device_id}/{kategori}/{subtopik}` (saat ini `{tenant}` = `uji`).

| Topik (`iot5/uji/{device_id}/...`) | Penerbit | Pelanggan | QoS | Retained | Keterangan |
|---|---|---|---|---|---|
| `state/online` | 5A | 5C | `1` | **Ya (`true`)** | Terbit saat `boot`/`reconnect`, saat mati terencana (`shutdown`), serta wajib didaftarkan sebagai **Last Will (LWT)** broker |
| `telemetry/inference` | 5A | 5C | `1` | Tidak | Keluaran inferensi model TinyML (klasifikasi/regresi) & `latensi_inferensi_us` |
| `telemetry/raw` | 5A | 5C | `0` | Tidak | Pembacaan ADC sensor gas (`TGS26xx`/`MQxxx` + `ADS1115`) |
| `telemetry/health` | 5A | 5C | `1` | Tidak | Kondisi memori (`heap_bebas_byte`), sinyal (`rssi_dbm`), `reset_reason`, `slot_aktif` |
| `event/alarm` | 5A | 5C | `1` | Tidak | Kejadian alarm ambang gas / kesalahan |
| `ota/status` | 5A | 5C | `1` | Tidak | Laporan transisi 10 keadaan OTA (`IDLE` s.d. `ROLLED_BACK`) |
| `ota/ack` | 5A | 5C | `1` | Tidak | Konfirmasi penerimaan tiap potongan `ota/chunk` |
| `ota/offer` | 5C | 5A | `1` | Tidak | Manifes pembaruan OTA dari Server OTA 5C ke perangkat 5A |
| `ota/chunk` | 5C | 5A | `1` | Tidak | Potongan biner `.bin` tersandi Base64 ber-checksum SHA-256 |

---

## 3. Medan Wajib Semua Pesan & Contoh Payload JSON

### A. 9 Medan Wajib Global (Wajib Ada di Setiap Pesan JSON)

| Medan | Tipe | Aturan |
|---|---|---|
| `schema_version` | `string` | Wajib `"1.0"` |
| `device_id` | `string` | Pola `^[a-z0-9-]+$` (1..64 karakter), identik dengan `{device_id}` topik & `username` MQTT |
| `msg_id` | `string` | Unik per perangkat (1..128 karakter, disarankan `{device_id}-b{boot}-{tag}-{seq}`) |
| `ts` | `string` | ISO-8601 UTC eksplisit, contoh `"2026-12-18T03:35:00Z"` |
| `ts_sync` | `boolean` | `true` setelah jam SNTP tersinkronisasi (`false` bila belum sinkron) |
| `uptime_ms` | `integer` | `>= 0` (lama menyala dalam milidetik sejak boot) |
| `fw_version` | `string` | Minimal 1 karakter (menjadi sumber versi firmware pada Panel D2 dasbor) |
| `mode` | `string` | Wajib `"live"` *(untuk pembacaan sensor ADC eksternal nyata)* atau `"replay"` *(cuplikan acuan)* |
| `synthetic` | `boolean` | Wajib `false` untuk perangkat fisik nyata |

### B. Contoh Payload Siap-Pakai per Topik

#### 1) `iot5/uji/g00-b02/state/online` (`QoS 1`, `retained = true`)
*Saat baru menyala/terhubung:*
```json
{
  "schema_version": "1.0",
  "device_id": "g00-b02",
  "msg_id": "g00-b02-b1-st-1",
  "ts": "2026-12-18T03:35:00Z",
  "ts_sync": true,
  "uptime_ms": 4200,
  "fw_version": "1.0.0",
  "mode": "live",
  "synthetic": false,
  "status": "online",
  "alasan": "boot",
  "slot_aktif": "A"
}
```
*Nilai valid lain:* saat konek ulang `alasan="reconnect"`, saat shutdown terencana `status="offline", alasan="shutdown"`, dan untuk **Last Will (LWT)** MQTT daftarkan pesan retained QoS 1 dengan `status="offline", alasan="will"`.

#### 2) `iot5/uji/g00-b02/telemetry/inference` (`QoS 1`, `retained = false`)
```json
{
  "schema_version": "1.0",
  "device_id": "g00-b02",
  "msg_id": "g00-b02-b1-inf-1",
  "ts": "2026-12-18T03:35:10Z",
  "ts_sync": true,
  "uptime_ms": 14200,
  "fw_version": "1.0.0",
  "mode": "live",
  "synthetic": false,
  "model_id": "tinyml-gas-v1",
  "model_sha256": "<sha256_model_64_hex_opsional>",
  "tugas": "klasifikasi",
  "label": "etanol",
  "label_idx": 0,
  "skor": [0.91, 0.04, 0.02, 0.01, 0.01, 0.01],
  "nilai": null,
  "nilai_satuan": null,
  "latensi_inferensi_us": 420
}
```
*(Catatan: untuk tugas `"regresi"`, isi `"label": null`, `"skor": null`, `"nilai": <angka>`, dan `"nilai_satuan": "ppm"`.)*

#### 3) `iot5/uji/g00-b02/telemetry/raw` (`QoS 0`, `retained = false`)
```json
{
  "schema_version": "1.0",
  "device_id": "g00-b02",
  "msg_id": "g00-b02-b1-raw-1",
  "ts": "2026-12-18T03:35:10Z",
  "ts_sync": true,
  "uptime_ms": 14250,
  "fw_version": "1.0.0",
  "mode": "live",
  "synthetic": false,
  "kanal": ["A0", "A1", "A2", "A3"],
  "nilai_adc": [18420, 14310, 9820, 12150],
  "nilai_satuan": "LSB",
  "suhu_c": 29.4,
  "kelembapan_rh": 64.2
}
```

#### 4) `iot5/uji/g00-b02/telemetry/health` (`QoS 1`, `retained = false`)
```json
{
  "schema_version": "1.0",
  "device_id": "g00-b02",
  "msg_id": "g00-b02-b1-hlth-1",
  "ts": "2026-12-18T03:35:15Z",
  "ts_sync": true,
  "uptime_ms": 19200,
  "fw_version": "1.0.0",
  "mode": "live",
  "synthetic": false,
  "heap_bebas_byte": 142800,
  "rssi_dbm": -58,
  "reconnect_count": 0,
  "publish_gagal_count": 0,
  "reset_reason": "poweron",
  "slot_aktif": "A"
}
```

#### 5) `iot5/uji/g00-b02/event/alarm` (`QoS 1`, `retained = false`)
```json
{
  "schema_version": "1.0",
  "device_id": "g00-b02",
  "msg_id": "g00-b02-b1-alm-1",
  "ts": "2026-12-18T03:35:20Z",
  "ts_sync": true,
  "uptime_ms": 24200,
  "fw_version": "1.0.0",
  "mode": "live",
  "synthetic": false,
  "jenis": "ambang_gas",
  "tingkat": "peringatan",
  "pesan": "Konsentrasi etanol melebihi ambang 250 ppm",
  "nilai_pemicu": 274.5,
  "ambang": 250.0
}
```
*(Medan `tingkat` hanya menerima `"info"`, `"peringatan"`, atau `"kritis"`.)*

---

## 4. Ringkasan Protokol OTA MQTT (Lampiran B)

1. Perangkat **subscribe** ke `iot5/uji/{device_id}/ota/offer` dan `iot5/uji/{device_id}/ota/chunk` (QoS 1).
2. Saat menerima `ota/offer`:
   - Kirim `ota/status` dengan `state="OFFERED"`.
   - Periksa `fw_version_code > versi_berjalan` (kecuali `allow_downgrade == true`; jika tidak, kirim `FAILED` + alasan `"versi_turun"`), cek `min_fw_version_code`, dan pastikan `fw_size_byte` muat di partisi pasif OTA (`ota_0`/`ota_1`).
   - Mulai penulisan ke partisi pasif (`DOWNLOADING`).
3. Saat menerima `ota/chunk`:
   - Decode `data` (Base64), cocokkan SHA-256 potongan mentah terhadap `chunk_sha256`, tulis secara **idempoten berbasis offset** (`seq * chunk_size_byte` lewat `esp_ota_write_with_offset`) ke partisi pasif, lalu terbitkan `ota/ack`.
4. Setelah seluruh `0 .. chunk_count - 1` diterima:
   - Kirim `VERIFYING` → hitung SHA-256 total isi partisi pasif dan cocokkan dengan `fw_sha256` (bila tidak cocok: `FAILED` + `"hash_tidak_cocok"`).
   - Bila cocok: kirim `READY_TO_BOOT` → `REBOOTING` → *reset* ke slot baru.
5. Setelah boot pada slot baru (**Uji Mandiri `SELF_TEST`**):
   - Kirim `SELF_TEST`, lalu verifikasi **3 syarat minimum**: (1) pembacaan ADC sensor berhasil & wajar, (2) inferensi vektor acuan TinyML tertanam sesuai, dan (3) Wi-Fi + MQTT terhubung & mampu menerbitkan status.
   - Bila **lulus semua**: kunci partisi (`esp_ota_mark_app_valid_cancel_rollback`) dan kirim `CONFIRMED` (`alasan: null`).
   - Bila **salah satu gagal / timeout**: kirim `ROLLED_BACK` (`alasan: "self_test_gagal"` atau `"self_test_timeout"`), panggil *rollback* ke partisi lama (`esp_ota_mark_app_invalid_rollback_and_reboot`), lalu kirim `ROLLED_BACK` (`alasan: "rollback_selesai"`) setelah berhasil boot kembali di slot lama.

> **Flow control peladen (`ota-ack-window-v6`, aktif di Railway sejak 2026-12-20):** peladen hanya mengirim paling banyak **4 potongan yang belum di-ACK** per papan. Potongan berikutnya baru dikirim setelah `ota/ack` masuk, sedangkan potongan tanpa ACK dikirim ulang (bisa tidak berurutan). Karena itu, **setiap potongan wajib dibalas satu `ota/ack`**, termasuk potongan duplikat. Tanpa ACK, unduhan akan berhenti di 4 potongan pertama.

---

## 4A. Wajib untuk `I3`: Berlangganan Ulang OTA Setiap Kali Tersambung Kembali

### Masalah yang Ditemukan pada `g00-b02`

| Kampanye | Peladen | Hasil |
|---|---|---|
| `ota-000011` | v5 | Unduh `216/1586`, lalu MQTT putus singkat. Setelah tersambung kembali (`alasan_state: telemetri`), papan tidak lagi menerima potongan → `FAILED` (`unduh_tidak_lengkap`). |
| `ota-000014` | v5 | Papan sudah pernah *reconnect* sebelumnya, tawaran `ota/offer` tidak direspons sama sekali → tertahan `OFFERED`. |
| `ota-000015` | v5 | Tepat setelah tombol RST: langsung merespons, unduh `306/1586`, lalu putus MQTT dan berhenti seperti `ota-000011`. |
| `ota-000017` | v6 | Papan tersambung ulang otomatis setelah broker di-*restart* (tanpa reboot), tawaran tidak direspons → tertahan `OFFERED`. |

Telemetri tetap masuk setelah *reconnect*, tetapi `ota/offer` dan `ota/chunk` tidak lagi diterima. Pola ini hampir pasti berarti `subscribe` OTA hanya dipanggil sekali di `setup()`, bukan setiap kali sambungan MQTT terbentuk. Bisa juga *flag* OTA di RAM masih terkunci dari sesi sebelumnya. Sebagai pembanding, papan 5C `g00-b01` yang berlangganan ulang di setiap *connect* lulus `ota-000018` pada peladen v6 (`1005/1005` potongan dalam sekitar 3 menit, `0` duplikat QoS 1).

### Perbaikan yang Diminta

1. **Panggil `subscribe` untuk `ota/offer` dan `ota/chunk` (QoS 1) di setiap kejadian tersambung**, bukan hanya di `setup()`. Terbitkan juga `state/online` dengan `alasan="reconnect"` di titik yang sama.
2. **Jangan biarkan *flag* OTA terkunci.** Setelah keadaan terminal (`FAILED`, `CONFIRMED`, `ROLLED_BACK`) atau setelah unduhan melewati `timeout_unduh_s` tanpa potongan baru, panggil `esp_ota_abort()` dan kosongkan status sesi, supaya `ota/offer` berikutnya bisa diproses tanpa RST.
3. **Bila koneksi putus di tengah `DOWNLOADING`, pertahankan sesi.** Selama `campaign_id` sama, lanjutkan menerima potongan setelah tersambung kembali. Peladen v6 otomatis mengirim ulang potongan yang belum ter-ACK begitu papan daring lagi (ditunggu hingga `90 s` tanpa ACK baru).
4. **Ukuran *buffer* MQTT minimal `4096` byte.** Potongan `1024` byte dalam Base64 + JSON berukuran sekitar `1,5 kB`.
5. **Opsional, disarankan:** jeda telemetri berkala selama `DOWNLOADING` agar Wi-Fi tidak berebut dengan aliran potongan.

**Contoh Arduino (`PubSubClient`):**

```cpp
void hubungkanMqtt() {
  while (!mqtt.connected()) {
    // LWT retained QoS 1: status="offline", alasan="will"
    if (mqtt.connect(DEVICE_ID, DEVICE_ID, MQTT_PASS, TOPIK_STATE, 1, true, PAYLOAD_WILL)) {
      mqtt.subscribe(TOPIK_OTA_OFFER, 1);   // wajib di SETIAP connect
      mqtt.subscribe(TOPIK_OTA_CHUNK, 1);
      terbitkanStateOnline(sudahPernahTerhubung ? "reconnect" : "boot");
      sudahPernahTerhubung = true;
    } else {
      delay(2000);
    }
  }
}

void setup() {
  mqtt.setBufferSize(4096);   // potongan 1024 B base64 + JSON
  // ...
}

void loop() {
  if (!mqtt.connected()) hubungkanMqtt();   // jalur reconnect memakai fungsi yang sama
  mqtt.loop();
  periksaTimeoutUnduhOta();                 // FAILED + esp_ota_abort() + reset flag
}
```

**Contoh ESP-IDF (`esp_mqtt_client`)**, diringkas dari firmware uji 5C [`firmware_uji_5c.ino`](../alat/firmware_uji_5c/firmware_uji_5c.ino) (`mqtt_event_handler`):

```c
case MQTT_EVENT_CONNECTED:
    esp_mqtt_client_subscribe(ev->client, t_offer, 1);   // dipanggil ulang di setiap reconnect
    esp_mqtt_client_subscribe(ev->client, t_chunk, 1);
    if (!g_boot_handled) {
        handle_post_connect_ota_and_boot();              // boot pertama: status boot + SELF_TEST bila ada
    } else {
        pub_state_online("online", "reconnect");
    }
    break;
case MQTT_EVENT_DISCONNECTED:
    // Jangan mengubah status OTA di sini; sesi DOWNLOADING dilanjutkan bila campaign_id sama.
    break;
```

**Cara menguji sendiri tanpa tim 5C:** saat papan sedang mengirim telemetri, matikan *access point* Wi-Fi sekitar 30 detik lalu nyalakan kembali (atau panggil `mqtt.disconnect()` lewat perintah serial). Setelah papan muncul `online` dengan `alasan="reconnect"` di Panel D1, kabari tim 5C untuk mengirim kampanye `1.0.1`. Papan harus langsung masuk `DOWNLOADING` **tanpa menekan RST**.

---

## 5. Aturan Validasi Platform (`V1–V8`)

Agar pesan tidak terbuang ke tabel `surat_mati` (Panel D5 dasbor):
- **Ukuran & Format (`V1`, `V6`):** JSON UTF-8 sah, maksimum **4096 byte** mentah.
- **Versi & Medan (`V2`, `V3`, `V4`):** `schema_version` wajib `"1.0"`, seluruh medan wajib ada, tipe & enum cocok dengan [`kontrak_mqtt_v1.0.md`](kontrak_mqtt_v1.0.md).
- **Kesesuaian ID (`V5`):** `username` MQTT == `{device_id}` topik == `device_id` JSON.
- **Deduplikasi QoS 1 (`V7`):** pasangan `(device_id, msg_id)` yang dikirim ulang akibat *reconnect* otomatis dibuang secara idempoten tanpa menduplikasi baris basis data.
- **Batas Kewajaran Numerik (`V8`):** pesan di luar batas berikut tetap tersimpan untuk audit tetapi ditandai `di_luar_rentang = true` (dikecualikan dari statistik laporan):
  - elemen `skor[]`: `[0.0, 1.0]`
  - `latensi_inferensi_us`: `>= 0`
  - `rssi_dbm`: `[-120.0, 0.0]`
  - `kelembapan_rh`: `[0.0, 100.0]`
  - `suhu_c`: `[-40.0, 125.0]`

---

## 6. Checklist Sesi Pengujian Integrasi `I1–I6` Bersama 5A–5C

1. **`I1` — Uji Muatan Perdana:** `g00-b02` (dan `g00-b03`) terhubung ke `roundhouse.proxy.rlwy.net:43571`, muncul `online` di `https://iot5c-platform-production.up.railway.app` (Panel D1), dan 0 pesan masuk ke `surat_mati` (Panel D5).
2. **`I2` — Telemetri Kontinu `≥ 30 menit` (`mode="live"`):** kedua papan (`g00-b02` & `g00-b03`) memakai firmware identik mengirim data sensor ADC nyata + inferensi `ts_sync=true, synthetic=false` agar sekaligus memenuhi syarat `T-STA-03` (`≥ 2` papan fisik, `≥ 3` sampel/papan).
3. **`I3` — OTA Sukses (`CONFIRMED`):** tim 5C mengunggah `.bin` versi baru Kelas 5A lewat Panel D4 dasbor → papan Kelas 5A mengunduh, `SELF_TEST` lulus, status akhir **`CONFIRMED`**, dan `fw_version` di Panel D2 berubah.
4. **`I4` — OTA Gagal / Rollback (`ROLLED_BACK`):** uji penolakan `versi_turun` (`FAILED`) dan skenario gagal `SELF_TEST` → papan otomatis kembali ke firmware lama dan tercatat **`ROLLED_BACK`** di Panel D4 & `registri_firmware.csv`.
5. **`I6` — Uji Ketahanan:** uji cabut daya / putus Wi-Fi (`offline_hilang` terpicu lewat LWT atau batas 90 detik) serta pemulihan antrean QoS 1 setelah tersambung kembali.
6. **`I5` — Pembangkitan Laporan PDF Gabungan:** setelah sesi `I1–I4` & `I6` selesai, tim 5C menjalankan `laporan_otomatis/jalankan.sh` atas basis data integrasi untuk menerbitkan laporan PDF evaluasi & uji hipotesis antarperangkat.
