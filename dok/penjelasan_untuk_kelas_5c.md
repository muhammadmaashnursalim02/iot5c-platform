# Catatan Teknis & Serah Terima Integrasi untuk Kelas 5C (Kelompok 7)

- **Dari:** Kelas 5A — Kelompok 9 (`g09`, `device_id = g00-b02`, `tenant = uji`)
- **Untuk:** Kelas 5C — Kelompok 7 (Muhammad Ma'ash Nursalim, Muhammad Bintang Al Ghozali, Felix Reinaldy Togarma)
- **Tugas & Dataset:** P3 — Dataset D3 (*Gas Sensor Array Under Dynamic Gas Mixtures*, UCI #322, DOI: `10.24432/C5WP4C`, Lisensi CC BY 4.0)
- **Broker Integrasi:** `mqtt://roundhouse.proxy.rlwy.net:43571` (TCP non-TLS)
- **Dasbor Platform 5C:** `https://iot5c-platform-production.up.railway.app`

---

## 1. Status Terkini Papan 5A (`g00-b02`) & Perbaikan Firmware (`K1`–`K7`)

Seluruh 7 poin perbaikan pada dokumen acuan `ketentuan_program_firmware_5a.md` dari tim Kelas 5C telah diimplementasikan pada firmware Rust (`esp-idf-svc` / ESP-IDF v5.3.2), dikompilasi ulang, dan di-*flash* ke papan **`g00-b02`** (`fw_version = 1.0.0`, `fw_version_code = 10000`, Slot `A`):

1. **K1 — *Re-subscribe* & `state/online` di setiap `Connected`:**
   Klien MQTT (`firmware/src/jaringan.rs`) memisahkan loop koneksi (`mqtt_conn`) sehingga pada setiap kejadian `Connected` (baik *boot* awal maupun *reconnect* otomatis tanpa tekan tombol RST), papan selalu melakukan *subscribe* ulang ke `iot5/uji/g00-b02/ota/offer` & `ota/chunk` (`QoS 1`) serta menerbitkan `state/online` (`retain: true`, `alasan: "boot"` atau `"reconnect"`). LWT terdaftar pada `state/online` (`"offline"`, `alasan: "will"`).
2. **K2 — Sesi `DOWNLOADING` Dipertahankan Saat Putus Sementara:**
   Kejadian `Disconnected` tidak memanggil `esp_ota_abort()` dan tidak mereset sesi OTA yang sedang aktif.
3. **K3 — Worker OTA Terpisah, *Erase* Bertahap, & Anti-Macet *Sliding Window* (`ota-ack-window-v6`):**
   Penulisan *flash* dipindahkan ke *worker thread* tersendiri (`ota_worker`) dengan *channel* aman (tanpa membuang potongan diam-diam), *erase* partisi pasif dilakukan bertahap per sektor 4 KB saat penulisan berlangsung agar tidak memblokir *keepalive* MQTT, serta **setiap potongan sah (termasuk duplikat `seq`) selalu dibalas 1 `ota/ack`** (`ok: true`, `diterima: true`, `chunk_hash_cocok: true`).
4. **K4 — Jeda Telemetri Saat `DOWNLOADING`:**
   Publikasi telemetri berkala (`telemetry/raw`, `telemetry/inference`, `telemetry/health`) dijeda otomatis selama `ota_active == true` agar tidak berebut jalur Wi-Fi/TCP dengan potongan OTA, dan otomatis berlanjut setelah status mencapai `CONFIRMED`, `FAILED`, atau `ROLLED_BACK`.
5. **K5 — Buffer & Keepalive:**
   Buffer MQTT RX dan TX disetel `4096` byte, *keepalive* `25` detik, serta seluruh muatan JSON publikasi dijaga $\le 4096$ byte dan tervalidasi UTF-8.
6. **K6 & K7 — Validasi Manifes, *Idempotent Offset*, `SELF_TEST` 3 Syarat, & *Rollback*:**
   Penulisan dilakukan ke offset `seq * chunk_size_byte`, SHA-256 biner total diverifikasi dari *flash* sebelum `esp_ota_set_boot_partition`, dan pasca-*reboot* firmware baru wajib lulus 3 syarat `SELF_TEST` (ADC/hardware, inferensi vektor acuan TinyML, dan koneksi Wi-Fi/MQTT) sebelum mengirim `CONFIRMED` serta memperbarui `state/online` dengan versi & slot baru. Bila gagal/timeout, papan otomatis *rollback* ke slot sebelumnya dan mengirim `ROLLED_BACK`.

---

## 2. Daftar Berkas Biner `.bin` Siap Uji (`I3` & `I4`)

Semua berkas biner terbaru berada di `C:\iot5p3\hasil\` beserta file `.sha256` masing-masing:

| Nama Berkas | Ukuran | `fw_version` | `fw_version_code` | SHA-256 | Kegunaan Uji |
|---|---:|---|---:|---|---|
| `iot5-p3-d3_v1.0.0.bin` | `1.674.528 B` | `1.0.0` | `10000` | `67dc121362b4df29e787884938d5d30f2c9195a17a480a825b0e2b3cb3f8a1c6` | Firmware dasar yang terpasang saat ini di **Slot A** (`g00-b02`). |
| `iot5-p3-d3_v1.0.1.bin` | `1.674.544 B` | `1.0.1` | `10001` | `cb9dbeb2b6659ae1eb55b0e22880996b5f2bb5c1f8142db009aef3c6fd1b912b` | **Untuk Uji `I3` (Upgrade normal):** target `CONFIRMED` di **Slot B**. |
| `iot5-p3-d3_v1.0.2-failtest-selftest.bin` | `1.674.528 B` | `1.0.2` | `10002` | `b720dc10d98452da4ba07b88740754ac1c47f1e6642e7649cb2e5ee233e61a08` | **Untuk Uji `I4` (Gagal `SELF_TEST` + *Rollback*):** dijalankan **setelah `v1.0.1` aktif**, target `ROLLED_BACK` kembali ke `v1.0.1` (Slot B). |
| `iot5-p3-d3_v1.0.1-failtest-selftest.bin` | `1.674.528 B` | `1.0.1` | `10001` | `8b50f34b4820a40c6c7bb46657f606d8858b30e300afb0909aba833fa557a0c8` | Alternatif uji `I4` gagal `SELF_TEST` langsung dari `v1.0.0`. |
| `iot5-p3-d3_v1.0.1-failtest-boot.bin` | `1.674.528 B` | `1.0.1` | `10001` | `f1903fc9356100842b98436a82a4fabfcb5f32edb88cc8a8ae069683af5cf61c` | Alternatif uji `I4` gagal *boot* / *watchdog* (`T-OTA-05`). |

### Urutan Pengujian OTA yang Disarankan (`I3` → `I4`)
1. **Uji `I3` (Sukses):** Unggah `iot5-p3-d3_v1.0.1.bin` (`version: "1.0.1"`, `fw_version_code: 10001`) di Panel D4 Railway dan jalankan kampanye ke `g00-b02` (`chunk_size = 1024` atau `2048`). Pastikan status berakhir di **`CONFIRMED`**, versi di dasbor menjadi **`1.0.1`** (`slot_aktif = B`), dan telemetri otomatis berlanjut.
2. **Uji `I4` (*Rollback*):** Setelah `g00-b02` berjalan di `v1.0.1`, unggah `iot5-p3-d3_v1.0.2-failtest-selftest.bin` (`version: "1.0.2"`, `fw_version_code: 10002`) dan jalankan kampanye ke `g00-b02`. Karena `FAILTEST_MODE=selftest`, papan akan masuk `SELF_TEST`, gagal, lalu kembali ke **`v1.0.1` (`Slot B`)** dengan status **`ROLLED_BACK`**.
3. *(Opsional Uji Anti-Downgrade):* Kirim ulang `v1.0.0` (`10000`) ketika `v1.0.1` (`10001`) sedang berjalan dengan `allow_downgrade = false` → papan langsung menolak di `OFFERED` menjadi **`FAILED` (`alasan: "versi_turun"`)**.

---

## 3. Penjelasan Muatan & Penanda Data dari Kelas 5A

- **Keselarasan Skema (`V1`–`V8`):** Seluruh 7 topik (`state/online`, `telemetry/inference`, `telemetry/raw`, `telemetry/health`, `event/alarm`, `ota/status`, `ota/ack`) telah membawa 9 medan wajib bersama (`schema_version: "1.0"`, `device_id`, `msg_id` unik per-boot `g00-b02-b{boot}-{tag}-{seq}`, `ts` UTC ISO-8601, `ts_sync`, `uptime_ms`, `fw_version`, `mode`, `synthetic`). Pada pengecekan terbaru di API `/api/ringkasan`, `g00-b02` berstatus **`ditolak = 0`** dan **`surat_mati = []`**.
- **Struktur `telemetry/inference` (Tugas Regresi P3):**
  - `tugas`: `"regresi"`, `nilai_satuan`: `"ppm"`, `model_id`: `"P3-ethylene_CO-ridge-i8-v1"`.
  - `nilai`: angka skalar utama (`ethylene` ppm) agar sesuai dengan `muatan_v1.0.json` (`["number", "null"]`).
  - `nilai_detail`: `{"ethylene": <f32>, "co": <f32>}` menyimpan kedua target prediksi P3.
- **Penjelasan `mode: "replay"` & `synthetic: false`:**
  - Kelompok 5A hanya difasilitasi 1 papan ESP32-S3 tanpa modul ADC `ADS1115` dan larik sensor gas Figaro fisik. Oleh karena itu, papan berjalan pada **`mode: "replay"`** (memutar 10 cuplikan mentah UCI D3 yang ditanam di *flash* serta menjalankan konversi `40000 / S_i`, ekstraksi 64 fitur, dan inferensi TinyML `int8` secara nyata di atas chip) dengan penanda **`"synthetic": false`**.
  - Apabila terdapat pengujian manual/simulasi dari skrip laptop Python, muatan selalu dikirim dengan **`"synthetic": true`** agar sistem 5C dapat menyaringnya dari statistik laporan resmi (`I5`).
- **Catatan Papan Kedua (`g00-b03`):** Karena fasilitas perangkat keras 5A hanya 1 papan (`g00-b02`), perbandingan antarperangkat nyata (`g00-b03`) dicatat terbuka sebagai keterbatasan perangkat keras.

---

## 4. Checklist Kerja Sama Akhir yang Dibutuhkan dari Kelas 5C

Untuk menuntaskan berkas integrasi bersama (`I1`–`I6`) dan pengumpulan akhir:
- [x] **I1:** Kontrak diperiksa silang & muatan perdana diterima (`ditolak = 0`, `surat_mati = []`).
- [x] **I2:** Telemetri kontinu $> 30$ menit berjalan aktif; mohon angka final jumlah baris tersimpan di DB 5C untuk dicocokkan dengan penghitung terbit 5A pada berita acara.
- [ ] **I3:** Jalankan kampanye OTA sukses (`v1.0.0` → `v1.0.1`) di Panel D4 untuk `g00-b02`.
- [ ] **I4:** Jalankan kampanye OTA gagal + *rollback* (`v1.0.1` → `v1.0.2-failtest-selftest`) di Panel D4 untuk `g00-b02`.
- [ ] **I6:** Uji ketahanan & pemulihan bersama (putus Wi-Fi / matikan papan paksa), lalu catat status `offline_hilang`, waktu pemulihan `reconnect`, dan data yang hilang.
- [ ] **I5 & Berkas Bersama dari 5C:** Mohon jalankan pembangkit laporan otomatis (`laporan_otomatis/jalankan.sh`) atas periode data `I2`–`I4` (dengan data `synthetic=true` tersaring keluar), serta bagikan salinan keluaran 5C untuk berita acara:
  1. PDF laporan otomatis + sumber `.tex` & `stat.json` (`I5`)
  2. Riwayat versi/kampanye OTA (`registri_firmware.csv`)
  3. Laporan penolakan muatan (`surat_mati` / `penghitung_penerimaan.csv`)
  4. Tangkapan layar dasbor D1–D6 + definisi aturan alarm
  5. Penandatanganan bersama `berita_acara_integrasi_I1.md`
