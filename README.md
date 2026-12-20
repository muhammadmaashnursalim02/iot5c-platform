# Platform IoT Kolaboratif — Kelas 5C (`iot5c-platform`)

Repositori implementasi **Kelas 5C** untuk tugas kolaboratif mata kuliah Teknologi IoT: broker MQTT Mosquitto ber-ACL, layanan *ingestion* & validasi deklaratif Rust, basis data PostgreSQL 16, dasbor web Axum (`D1`–`D6`), peladen pembaruan OTA MQTT, firmware klien uji ESP32-S3 (`app0`/`app1` OTA & SNTP), serta rantai pembangkit laporan PDF otomatis.

> **Ringkasan Status Terkini:** Lihat [Status Proyek & Rencana Lanjutan](STATUS-PROYEK.md) untuk posisi terbaru proyek (termasuk produksi Railway, uji OTA Railway `ota-ack-retry-v5` dan flow control `ota-ack-window-v6`, hasil integrasi `g00-b02` dengan `I3` dan `I4` lulus, dan daftar tahap yang kurang), serta [Penjelasan Alur Sistem Lengkap](dok/penjelasan-sistem.md) untuk panduan belajar dari awal hingga akhir.
>
> **Bahan Presentasi & Demo:** [Persiapan Demo](dok/persiapan-demo.md) (rangkuman kesesuaian panduan, pertanyaan dasar, langkah demo), [Panduan Presentasi & Kamus Dasbor](dok/panduan-presentasi.md), dan [Panduan Pengujian Manual](dok/panduan-pengujian-manual.md).

---

## 1. Identitas Kelompok & Pembagian Kerja Sebenarnya

- **Kelas:** 5C
- **Nomor Kelompok:** Kelompok 7
- **Daftar Anggota & Pembagian Peran (Bagian 15.2):**
  - **Muhammad Ma'ash Nursalim** (`2042241012`) — **Fokus Teknis:** perancangan & implementasi end-to-end broker Mosquitto & ACL, layanan ingestion & validasi skema Rust (`V1`–`V8`), skema/migrasi PostgreSQL 16 & deduplikasi DDL, dasbor Axum (`D1`–`D6`), server OTA MQTT, firmware uji ESP32-S3 (`app0`/`app1` OTA, SNTP, rollback), serta skrip pengujian otomatis & keamanan.
  - **Muhammad Bintang Al Ghozali** (`2042241060`) — **Fokus Laporan:** penyusunan struktur & redaksi laporan (`dok/laporan.tex`, `README.md`), integrasi rantai laporan otomatis (`agregasi.py`, `statistik.py`, `bangkit_nilai.py`, `gnuplot`, kompilasi `pdflatex` tanpa `-shell-escape`), kurasi bukti pengujian & tangkapan dasbor, serta audit kelengkapan matriks Lampiran C dan Pernyataan Integritas.
  - **Felix Reinaldy Togarma** (`2042241070`) — **Fokus Teori:** kajian landasan teori & spesifikasi protokol (MQTT 5.0, QoS 1/LWT, JSON Schema, arsitektur partisi A/B OTA ESP-IDF), penyelarasan draf kontrak lintas kelas (`kontrak/kontrak_mqtt_v1.0.md`, `kontrak/kontrak_ota_v1.0.md`), formulasi matematis metrik & uji hipotesis nonparametrik (*Mann–Whitney U*, *Kruskal–Wallis*, autokorelasi lag-1, *bootstrap* 95%, koreksi Bonferroni), serta rujukan pustaka.

---

## 2. Perintah Tunggal Kompilasi, Rantai Laporan, & Pengoperasian Platform

> **Catatan Windows:** Pastikan PostgreSQL (`iot5c`) aktif dan `.env` sudah dibuat dari [`.env.contoh`](.env.contoh) sebelum menjalankan layanan/pengujian basis data.

### a. Perintah Tunggal Kompilasi Laporan Penugasan (`dok/laporan.pdf`)
- **Windows (PowerShell):**
  ```powershell
  & 'C:\Program Files\Git\bin\bash.exe' dok/kompilasi.sh
  ```
- **Git Bash / Linux / macOS:**
  ```bash
  ./dok/kompilasi.sh
  ```
  Menjalankan `pdflatex -no-shell-escape`, `bibtex`, dan `pdflatex` 2x di direktori kerja terisolasi dengan cadangan `nilai_contoh.tex` bila `hasil/` belum dibangkitkan.

### b. Perintah Tunggal Rantai Laporan Otomatis (`hasil/laporan_YYYYMMDD.pdf`)
- **Windows (PowerShell):**
  ```powershell
  & 'C:\Program Files\Git\bin\bash.exe' laporan_otomatis/jalankan.sh 2026-12-11 2026-12-17
  ```
- **Git Bash / Linux / macOS:**
  ```bash
  ./laporan_otomatis/jalankan.sh 2026-12-11 2026-12-17
  ```
  Periode tanggal (`<YYYY-MM-DD_awal> <YYYY-MM-DD_akhir>`) adalah parameter perintah, menghasilkan `hasil/dat/*.dat`, `hasil/stat.json` (+ `.sha256`), `hasil/penghitung_penerimaan.csv`, `hasil/gbr/*.pdf`, `hasil/perantara/nilai.tex`, `hasil/perantara/tabel_*.tex`, serta `hasil/laporan_<akhir>.pdf` (+ `.sha256`).

### c. Pembangunan & Menjalankan Layanan Platform + Pengujian E2E & ESP32-S3
```powershell
# 1. Siapkan .env lalu inisialisasi & migrasi PostgreSQL iot5c
psql -U postgres -d iot5c -f platform/basisdata/skema.sql
Get-ChildItem platform\basisdata\migrasi\*.sql | Sort-Object Name | ForEach-Object { psql -U postgres -d iot5c -f $_.FullName }

# 2. Siapkan konfigurasi runtime & passwd Mosquitto dari .env, lalu jalankan broker
& 'C:\Program Files\Git\bin\bash.exe' broker/siapkan_broker.sh
& 'C:\Program Files\mosquitto\mosquitto.exe' -c broker/mosquitto.runtime.conf

# 3. Build dan jalankan layanan Rust (ingestion + dasbor di http://127.0.0.1:3000)
cargo build --manifest-path platform/Cargo.toml
.\platform\target\debug\ingestion.exe
.\platform\target\debug\dasbor.exe

# 4. Rangkaian uji otomatis perangkat lunak & perangkat keras ESP32-S3 (alat/)
C:\Python314\python.exe alat\uji_acl_state_dedup.py
C:\Python314\python.exe alat\uji_validasi_skema.py
C:\Python314\python.exe alat\uji_dasbor_ota.py
C:\Python314\python.exe alat\uji_ota_negatif.py
C:\Python314\python.exe alat\uji_esp32_hw_ota.py
C:\Python314\python.exe alat\uji_keamanan_laporan.py
```

> **Deploy Online (Railway):** Panduan langkah demi langkah untuk menjalankan 4 layanan (`Postgres`, `mosquitto` + TCP Proxy, `ingestion`, `dasbor`) di Railway tersedia pada [`DEPLOY_RAILWAY.md`](DEPLOY_RAILWAY.md). Dasbor produksi antarmuka *Light Bento* tayang di https://iot5c-platform-production.up.railway.app, dengan broker MQTT TCP Proxy `mqtt://roundhouse.proxy.rlwy.net:43571` (`allow_anonymous false`, tenant `uji`) dan uji E2E OTA Railway telah terverifikasi pada peladen `ota-ack-retry-v5` maupun peladen aktif saat ini `ota-ack-window-v6` (flow control berbasis ACK, `ota-000018`: `1005/1005` potongan, 0 duplikat). Pada peladen `v6` pula, uji OTA lintas kelas pada papan Kelas 5A `g00-b02` lulus: `ota-000022` (`I3`, naik `1.0.0` → `1.0.1` slot B, `1636/1636` potongan), `ota-000021` (`I4`, *rollback* atas gagal uji mandiri walau koneksi sempat putus 2×), dan `ota-000023` (`I4`, tawaran turun versi ditolak dalam `3,3` detik).

---

## 3. Daftar Versi Alat & Pustaka

Seluruh versi berikut tercatat langsung pada lingkungan pengembangan:

| Komponen | Versi Terpasang |
|---|---|
| Python | `Python 3.14.7` |
| Pustaka Python | `scipy 1.18.1`, `numpy 2.5.3`, `paho-mqtt 2.2.0` |
| Rust & Cargo | `rustc 1.99.1 (58cf8f9c3 2026-10-13)`, `cargo 1.99.1 (5f94df478 2026-08-27)` |
| Crate `platform/ingestion` | `tokio 1`, `rumqttc 0.24`, `sqlx 0.8`, `serde_json 1`, `chrono 0.4`, `dotenvy 0.15`, `regex 1` (pinning di `platform/Cargo.lock`) |
| Crate `platform/dasbor` | `axum 0.8`, `tokio 1`, `tower-http 0.6`, `sqlx 0.8`, `serde 1`, `serde_json 1`, `chrono 0.4`, `dotenvy 0.15`, `rumqttc 0.24`, `sha2 0.10`, `hex 0.4`, `base64 0.22` |
| Firmware ESP32-S3 | `arduino-cli 1.4.1`, core `esp32:esp32 3.3.8` (`esp32s3-libs 3.3.8`, partisi `app3M_fat9M_16MB`), `espflash` |
| Basis Data | `PostgreSQL 16.16` |
| Broker MQTT | `Eclipse Mosquitto 2.1.4` |
| Grafik | `gnuplot 6.0 patchlevel 4` |
| Distribusi TeX | `MiKTeX 25.12` (`MiKTeX-pdfTeX 4.23`, `MiKTeX-BibTeX 4.2`) |

---

## 4. Peta Berkas Keluaran ke Angka, Tabel, dan Gambar Laporan

Seluruh angka pada [`hasil/laporan_20261217.pdf`](hasil/laporan_20261217.pdf) dan [`dok/laporan.pdf`](dok/laporan.pdf) disuntikkan via [`hasil/perantara/nilai.tex`](hasil/perantara/nilai.tex) dan `hasil/perantara/tabel_*.tex` (berasal dari [`hasil/stat.json`](hasil/stat.json)):

| Elemen di Laporan | Berkas Data / Sumber | Skrip / Kueri Penghasil |
|---|---|---|
| Halaman Metadata (`periode`, `waktu`, `baris`, `SHA-256`) | `hasil/dat/metadata_cakupan.dat`, `hasil/stat.json` | `laporan_otomatis/query/agregasi.sql`, `tools/statistik.py`, `tools/bangkit_nilai.py` |
| Gambar 1 (`penerimaan_per_perangkat.pdf`) & ringkasan penerimaan | `hasil/dat/penerimaan_perangkat.dat`, `hasil/penghitung_penerimaan.csv` | `tools/agregasi.py`, `gnuplot/penerimaan_per_perangkat.gp` |
| Gambar 2 (`penerimaan_per_jam.pdf`) | `hasil/dat/penerimaan_per_jam.dat` | `tools/agregasi.py`, `gnuplot/penerimaan_per_jam.gp` |
| Gambar 3 (`alasan_penolakan.pdf`) & Tabel 1 (`tabel_alasan.tex`) | `hasil/dat/alasan_penolakan.dat`, `hasil/surat_mati_contoh.csv` | `tools/agregasi.py`, `gnuplot/alasan_penolakan.gp`, `tools/bangkit_nilai.py` |
| Gambar 4 (`ketersediaan_perangkat.pdf`) & Tabel 2 (`tabel_perangkat.tex`) | `hasil/dat/ketersediaan_perangkat.dat`, `hasil/dat/riwayat_state.dat`, `hasil/dat/ketersediaan_ringkas.dat` | `tools/statistik.py`, `gnuplot/ketersediaan_perangkat.gp`, `tools/bangkit_nilai.py` |
| Gambar 5 (`inferensi_sebaran.pdf`) & Tabel 3 (`tabel_inferensi.tex`) + 5-angka regresi | `hasil/dat/inferensi_sebaran.dat`, `hasil/dat/inferensi_sampel.dat`, `hasil/dat/inferensi_label.dat` | `tools/agregasi.py`, `tools/statistik.py`, `gnuplot/inferensi_sebaran.gp` |
| Gambar 6 (`latensi_cdf.pdf`) & persentil latensi | `hasil/dat/latensi.dat`, `hasil/dat/latensi_cdf.dat`, `hasil/dat/latensi_p95.dat` | `tools/agregasi.py`, `tools/statistik.py`, `gnuplot/latensi_cdf.gp` |
| Gambar 7 (`ota_kampanye.pdf`) & Tabel 4 (`tabel_ota.tex`) | `hasil/dat/ota_kampanye.dat`, `hasil/registri_firmware.csv` | `tools/agregasi.py`, `gnuplot/ota_kampanye.gp`, `platform/dasbor/src/main.rs` |
| Gambar 8 (`ota_timeline.pdf`) & Tabel 5 (`tabel_ota_durasi.tex`) | `hasil/dat/ota_riwayat.dat`, `hasil/dat/ota_timeline.dat` | `tools/agregasi.py`, `tools/statistik.py`, `gnuplot/ota_timeline.gp` |
| Tabel 6 (`tabel_pembandingan.tex`) & Bagian 7 Uji Hipotesis | `hasil/dat/inferensi_sampel.dat`, `hasil/stat.json` | `tools/statistik.py`, `tools/bangkit_nilai.py` |
| Uji Perangkat Keras ESP32-S3 (`T-OTS-01`, `CONFIRMED`, `versi_turun`, `ROLLED_BACK`) | `hasil/bukti_esp32_hardware.log`, `hasil/serial_esp32_ota_e2e.log`, `hasil/registri_firmware.csv` | `alat/firmware_uji_5c/firmware_uji_5c.ino`, `alat/uji_esp32_hw_ota.py` |
| Uji E2E OTA Railway (`ota-ack-retry-v5`, `g00-b01`) | `hasil/bukti_ota_railway_5c.log`, `hasil/bukti_ota_railway_5c_20261219.log` | Peladen Railway `dasbor` + papan fisik `g00-b01` |
| Uji Flow Control OTA Railway (`ota-ack-window-v6`, `g00-b01`) | `hasil/bukti_ota_railway_window_v6_b01.log`, `hasil/serial_ota_railway_window_v6_b01.log` | Peladen Railway `dasbor` + papan fisik `g00-b01`; uji simulasi `cargo test -p dasbor -- --ignored` |
| Bukti Percobaan Integrasi Kelas 5A (`g00-b02` di Railway) | `hasil/bukti_integrasi_I3_ota_5a.log`, `hasil/bukti_integrasi_I3_ota_5a_v5.log`, `hasil/bukti_integrasi_I3_ota_5a_jeda480.log`, `hasil/bukti_integrasi_I3_ota_5a_b6_jeda480.log`, `hasil/bukti_integrasi_I3_ota_5a_window_v6.log`, `hasil/bukti_integrasi_I3_ota_5a_window_v6_20261220.log` | Broker/dasbor Railway + papan Kelas 5A `g00-b02` |
| Uji Integrasi OTA Lintas Kelas `I3`–`I4` (`ota-ack-window-v6`, `g00-b02`, 20 Des 2026) | `hasil/bukti_integrasi_I3_confirmed_5a_window_v6_20261220.log` (`ota-000022`), `hasil/bukti_integrasi_I4_rollback_5a_window_v6_20261220.log` (`ota-000021`), `hasil/bukti_integrasi_I4_downgrade_5a_window_v6_20261220.log` (`ota-000023`) | Peladen Railway `dasbor` + papan Kelas 5A `g00-b02` (`alat/ota_runners/ota_manual_v6.py`) |
| Tangkapan Antarmuka Dasbor `D1–D6` | `dok/tangkapan_dasbor/dasbor_d1_d3.png`, `dasbor_d5_d6.png`, `dasbor_d4_ota.png` | `dasbor.exe` + `dasbor_web/` |
| Tabel C.2 & C.3 (`dok/laporan.pdf`) | `hasil/surat_mati_contoh.csv`, `hasil/bukti_*.log` | `alat/uji_*.py` |

---

## 5. Daftar Butir yang Belum Selesai (Status Terbuka)

1. **Pembacaan larik sensor gas ADC eksternal nyata (mode langsung):** papan fisik ESP32-S3 `g00-b01` yang diuji berstatus polos (suhu internal *chip* dan TinyML *replay*), sedangkan papan Kelas 5A `g00-b02` baru mengirim mode *replay*.
2. **Uji hipotesis antarperangkat fisik (`T-STA-03`):** skrip `laporan_otomatis/tools/statistik.py` (Mann–Whitney U, Kruskal–Wallis, autokorelasi lag-1, *bootstrap* CI 95%, Bonferroni) sudah siap, namun belum tersedia dua papan fisik berfirmware identik yang masing-masing memenuhi syarat minimal 3 sampel non-sintetis.
3. **Pembekuan kontrak M2 dan sisa integrasi lintas kelas (`I1`, `I2`, `I5`, `I6`):** papan 1 Kelas 5A (`g00-b02`) sudah terhubung stabil ke Railway (`51.783` pesan diterima, `0` ditolak, `0` surat mati, mode *replay*), dan uji OTA `I3` serta `I4` pada papan tersebut sudah **lulus** (`ota-000021`–`ota-000023`, 20 Des 2026). Yang tersisa: pembekuan 2 medan `[ISI]` pada [`kontrak/kontrak_mqtt_v1.0.md`](kontrak/kontrak_mqtt_v1.0.md) (baris 38 & 40) dan perubahan status draf kontrak MQTT dan OTA menjadi final, koneksi papan kedua `g00-b03`, pembacaan mode langsung minimal 30 menit (`I2`), laporan gabungan `I5`, serta berita acara integrasi untuk seluruh sesi (`I6` ketahanan sudah terbukti sebagian: LWT, sambung ulang tanpa RST, dan deduplikasi QoS 1).
4. **Verifikasi akhir keamanan & arsip laporan:** `hasil/laporan_20261217.pdf` sudah dibangun ulang memakai templat IEEE terbaru (4 halaman, `0` galat, `0` *overfull*) dan ketiga tangkapan dasbor *Light Bento* sudah diperbarui; opsional jalankan ulang `alat/uji_keamanan_laporan.py` sebelum penyerahan akhir.
5. **Desain PPT Platform Data (FigCraft → Canva):** 3 slide *Platform Data* sudah selesai di `desain_dasbor/PPT_Platform_Data_5C.figcraft` (ekspor PNG `3A`–`3C` di `desain_dasbor/export_ppt/`); sudah dimasukkan ke Canva *"Salinan dari PPT IOT"* (halaman 3–5, 20 Des 2026) dengan istilah yang disederhanakan dan tanpa garis bawah.
6. **Tanda tangan lembar integritas:** identitas kelompok, NIM, dan rincian peran telah lengkap; tanda tangan fisik/digital pada halaman Pernyataan Integritas [`dok/laporan.pdf`](dok/laporan.pdf) perlu dibubuhkan sebelum penyerahan arsip akhir.
7. **Status akhir kampanye OTA tertimpa `IDLE`:** laporan `ota/status: IDLE` dari papan sesaat setelah *boot* menimpa status terminal (`CONFIRMED`/`ROLLED_BACK`) pada tabel `ota_perangkat` dan registri CSV (teramati pada `ota-000021` dan `ota-000022`). Hasil sebenarnya dibuktikan dari log pemantau dan versi firmware aktif papan; perbaikan di layanan `ingestion` agar status terminal tidak ditimpa masih terbuka.
8. **Pengamanan lanjutan:** dasbor web dan API OTA (`/api/ota/unggah`, `/api/ota/kampanye`) belum memakai login atau token, dan broker publik Railway (TCP Proxy) belum memakai TLS. Pengaman yang sudah ada: hanya akun platform yang boleh menerbitkan `ota/offer`/`ota/chunk` (ACL), verifikasi SHA-256, anti-downgrade, dan *rollback* otomatis atas gagal uji mandiri.

Rincian langkah lanjutan yang terurut tersedia pada [`STATUS-PROYEK.md`](STATUS-PROYEK.md).

---

## 6. Daftar Pernyataan `[PERLU VERIFIKASI]` dan Alasannya

| Topik di Laporan | Alasan Verifikasi Belum Dapat Dilakukan |
|---|---|
| Cakupan inferensi sensor gas nyata (mode langsung, Bagian 4) | Pengujian papan `g00-b01` menggunakan papan polos tanpa modul larik sensor gas eksternal (`TGS26xx`/`MQxxx`), dan papan `g00-b02` Kelas 5A sejauh ini baru mengirim mode *replay*. |
| Pembandingan antarperangkat fisik (`T-STA-03`) | Belum tersedia dua papan fisik berfirmware identik yang masing-masing menyuplai minimal 3 sampel non-sintetis pada kondisi pengujian setara. |
| Integrasi lintas kelas (`I1`, `I2`, `I5`, `I6`) | `I3` dan `I4` sudah lulus pada `g00-b02` (`ota-000021`–`ota-000023`), dan telemetri `g00-b02` tercatat `51.783` pesan dengan `0` surat mati; namun pembekuan 2 kolom `[ISI]` kontrak M2, koneksi `g00-b03`, mode langsung, laporan gabungan `I5`, dan seluruh berita acara integrasi belum diselesaikan. |

---

## 7. Pernyataan Kebersihan Kredensial & Kunci Privat

Arsip repositori ini **tidak memuat kredensial, kata sandi, token, maupun kunci privat/sertifikat klien (`.pem`, `.key`)**:
- Templat konfigurasi disediakan tanpa nilai rahasia di [`.env.contoh`](.env.contoh) dan [`alat/firmware_uji_5c/secrets.h.contoh`](alat/firmware_uji_5c/secrets.h.contoh), sementara berkas sensitif (`.env`, `alat/firmware_uji_5c/secrets.h`, `broker/passwd`, `broker/*.runtime.conf`, `*.pem`, `*.key`, `hasil/`, `ota_bin/`) dikecualikan melalui [`.gitignore`](.gitignore).
- Tangkapan layar di `dok/tangkapan_dasbor/` tidak menampilkan bilah alamat, token, maupun kredensial.
- Pemindaian otomatis oleh [`alat/uji_keamanan_laporan.py`](alat/uji_keamanan_laporan.py) (`T-SEC-04`) terhadap seluruh berkas terlacak Git maupun seluruh riwayat commit (`git log -p --all`) menghasilkan **0 temuan** dan belum pernah ada rahasia yang ter-commit.

---

## Struktur Direktori Utama (Bagian 15 Listing 15.2)

- `README.md` — dokumentasi utama (tujuh butir wajib Bagian 15.2)
- `STATUS-PROYEK.md` — pelacak posisi terkini proyek, bukti verifikasi, kekurangan terbuka, dan panduan langkah lanjutan
- `platform/` — layanan Rust (`ingestion/`, `dasbor/`), skema validasi JSON (`skema/muatan_v1.0.json`), DDL & migrasi (`basisdata/`)
- `broker/` — templat konfigurasi & ACL Mosquitto serta skrip pembentuk sandi lokal (`siapkan_broker.sh`)
- `dasbor_web/` — aset antarmuka web panel `D1`–`D6` (gaya *Light Bento*)
- `alat/` — simulator, skrip pengujian E2E (`uji_*.py`), serta firmware klien uji ESP32-S3 (`firmware_uji_5c/`)
- `laporan_otomatis/` — kueri SQL, skrip agregasi/statistik/nilai, templat `.gp` & `.tex` (format IEEE), dan pembangkit satu perintah `jalankan.sh`
- `hasil/` — keluaran lokal ter-gitignore (`stat.json`, `.dat`, `.pdf`, `.csv`, `bukti_*.log`, `serial_esp32_*.log`)
- `dok/` — sumber laporan penugasan [`laporan.tex`](dok/laporan.tex), [`referensi.bib`](dok/referensi.bib), skrip [`kompilasi.sh`](dok/kompilasi.sh), panduan sistem [`penjelasan-sistem.md`](dok/penjelasan-sistem.md), bahan presentasi dan demo ([`persiapan-demo.md`](dok/persiapan-demo.md), [`panduan-presentasi.md`](dok/panduan-presentasi.md), [`panduan-pengujian-manual.md`](dok/panduan-pengujian-manual.md)), tangkapan antarmuka [`tangkapan_dasbor/`](dok/tangkapan_dasbor/), dan hasil [`laporan.pdf`](dok/laporan.pdf)
- `kontrak/` — [`kontrak_mqtt_v1.0.md`](kontrak/kontrak_mqtt_v1.0.md), [`kontrak_ota_v1.0.md`](kontrak/kontrak_ota_v1.0.md), dan [`panduan_integrasi_kelas_5a.md`](kontrak/panduan_integrasi_kelas_5a.md)
