# Status Proyek & Rencana Lanjutan — Platform IoT Kelas 5C (Kelompok 7)

Dokumen ini menjadi acuan tunggal (*handoff*) mengenai posisi (*state*) proyek **Platform IoT Kelas 5C** saat ini, bukti verifikasi yang sudah tercatat, daftar kekurangan yang masih terbuka, serta panduan langkah berurutan untuk melanjutkan ke tahap berikutnya.

- **Tanggal Pembaruan:** 20 Desember 2026 (malam — pasca lulus `I3` & `I4` lintas kelas 5A–5C)
- **Cabang GitHub:** `main` (peladen OTA v6 dari commit `c0a6819`; lihat `git log` untuk commit terbaru)
- **Dasbor & Peladen OTA Produksi (Railway):** https://iot5c-platform-production.up.railway.app
- **Broker MQTT Publik (Railway TCP Proxy):** `mqtt://roundhouse.proxy.rlwy.net:43571` (`allow_anonymous false`, tenant `uji`)
- **Versi Peladen OTA Aktif di Railway:** `ota-ack-window-v6` (flow control berbasis ACK; sebelumnya `ota-ack-retry-v5`)
- **Tautan Cepat:** [Panduan Presentasi & Kamus Dasbor](dok/panduan-presentasi.md) | [Panduan Pengujian Manual](dok/panduan-pengujian-manual.md) | [Ketentuan Firmware Kelas 5A](kontrak/ketentuan_program_firmware_5a.md) | [Panduan Utama Proyek (README)](README.md) | [Penjelasan Alur Sistem Lengkap](dok/penjelasan-sistem.md) | [Panduan Integrasi Kelas 5A](kontrak/panduan_integrasi_kelas_5a.md) | [Panduan Deploy Railway](DEPLOY_RAILWAY.md)

---

## 1. Posisi Proyek Saat Ini (Sudah Selesai & Terverifikasi)

### a. Infrastruktur Lokal & Uji Fisik ESP32-S3 (`24/25` Butir Tabel C.2 Lulus)
- **Broker & Keamanan:** Eclipse Mosquitto 2.1.4 ber-ACL dengan akses anonim dinonaktifkan serta hak akses minimum per perangkat dan akun layanan `platform5c`.
- **Layanan Ingestion & Basis Data:** Layanan Rust (`tokio`, `rumqttc`, `sqlx`) dengan validasi deklaratif JSON Schema (`V1`–`V8`), pelacakan tiga keadaan perangkat (daring, luring terencana, luring mendadak melalui LWT dan pengawas periodik 90 detik), serta PostgreSQL 16 (11 tabel inti, deduplikasi DDL komposit, dan 5 indeks sekunder; eksekusi agregasi SQL `1555,56 ms`).
- **Uji Perangkat Keras Lokal (`g00-b01`, port `COM6`):** Sinkronisasi waktu SNTP UTC, 100 inferensi TinyML mode *replay* pada papan ESP32-S3 polos (median `46,00 µs`, rentang `45–82 µs`), serta tiga skenario OTA lokal lintas partisi A/B:
  - `ota-000016`: pembaruan `1.2.3` (slot A) → `1.3.0-hw` (slot B), `503/503` potongan, status **CONFIRMED** dalam ~28 detik.
  - `ota-000017`: penolakan penurunan versi `1.2.3`, status **FAILED** (`0/503` potongan).
  - `ota-000018`: biner uji gagal `1.4.0-failtest`, diunduh `503/503` lalu otomatis **ROLLED BACK** ke `1.3.0-hw` (slot B).
- **Rantai Laporan Otomatis & Keamanan:** Periode pengamatan lokal `2026-12-11` s.d. `2026-12-17` menghasilkan `1.281` pesan diterima, `9` ditolak, `12` duplikat, `116` catatan surat mati, median latensi `767,65 ms`, P95 `1268,46 ms`, dan `18` kampanye OTA. Pengujian keamanan dan reproduktibilitas (`T-SEC-01..04` dan `T-REP-02`) dinyatakan lulus tanpa temuan kredensial.

### b. Produksi Railway & Uji E2E OTA Railway (`hasil/bukti_ota_railway_5c.log`, 18 Des 2026)
Seluruh tiga skenario OTA telah lulus langsung melalui jaringan internet pada peladen Railway **`ota-ack-retry-v5`** menggunakan papan fisik `g00-b01`:

| Uji | Kampanye | Skenario | Hasil Terverifikasi |
|---|---|---|---|
| Uji 1 | `ota-000006` | Pembaruan A ke B | `1.2.3` (slot A) → `1.3.0-rly` (slot B), `1005/1005` potongan, **CONFIRMED** (`379,6` detik). |
| Uji 2 | `ota-000007` & `ota-000008` | Anti penurunan versi | Tawaran `1.2.3` saat aktif `1.3.0-rly` ditolak, **FAILED** alasan penurunan versi (`0/1005` potongan). |
| Uji 3 | `ota-000010` | *Rollback* otomatis | `1.4.0-rly-fail` diunduh `1005/1005`, gagal uji mandiri (`self_test_gagal` → `rollback_selesai`), **ROLLED BACK** dan pulih daring pada `1.3.0-rly` (slot B) dalam `318,4` detik. |

Penghitung total Railway per `2026-12-18T09:40:13Z`: **`15.785` diterima** (`g00-b01`: `5.133`, `g00-b02`: `10.652`), **`0` ditolak**, **`1.854` duplikat**, dan **`0` surat mati**.

### c. Desain Ulang Dasbor Web Light Bento (Commit `e14763d`)
- Antarmuka pada [dasbor web](dasbor_web/) (`index.html`, `style.css`, `app.js`, serta 7 aset PNG di [folder aset](dasbor_web/assets/)) telah diperbarui ke gaya *Light Bento* dengan teks natural Bahasa Indonesia (bebas garis bawah dan garis hubung kaku).
- Keenam panel operasional (`D1`–`D6`) telah diverifikasi di peramban dan tayang langsung di Railway.

### d. Laporan Format Jurnal IEEE Dua Kolom (Commit `58e3e25`)
- [Laporan utama PDF](dok/laporan.pdf) (8 halaman, disusun dari [dok/laporan.tex](dok/laporan.tex)) telah diformat ke tata letak IEEE dua kolom dengan 0 galat, 0 peringatan *overfull*, bebas garis bawah pada narasi maupun tabel, serta Lampiran A satu kolom penuh.
- [Templat laporan otomatis](laporan_otomatis/templat/laporan.tex) telah diselaraskan ke tata letak IEEE dua kolom (4 halaman uji kompilasi bersih).
- Skrip grafik [alasan penolakan](laporan_otomatis/gnuplot/alasan_penolakan.gp) dan [sebaran inferensi](laporan_otomatis/gnuplot/inferensi_sebaran.gp) membersihkan garis bawah saat dirender tanpa mengubah berkas data sumber maupun hash statistik.

### e. Uji Ulang Produksi Railway & Progres Integrasi Lintas Kelas 5A–5C (19 Des 2026)
- **Uji ulang `g00-b01` (Kelas 5C) di Railway `ota-ack-retry-v5` — Lulus ([bukti_ota_railway_5c_20261219.log](hasil/bukti_ota_railway_5c_20261219.log)):**
  - `ota-000012` (anti penurunan versi `1.3.0-rly` → `1.2.3`): **LULUS** dalam **4,3 detik** (`FAILED`, `versi_turun`, `0/1005` potongan).
  - `ota-000013` (*rollback* otomatis `1.3.0-rly` → `1.4.0-rly-fail`): **LULUS** dalam **274,4 detik** (`1005/1005` potongan → `REBOOTING` → `ROLLED_BACK`, `self_test_gagal`, kembali daring sehat pada `1.3.0-rly` slot `B`).
- **Papan 1 Kelas 5A (`g00-b02`) terhubung stabil di Railway** untuk telemetri mode *replay* setiap 2 detik (model `P3-ethylene_CO-ridge-i8-v1`, SNTP sinkron, non-sintetis, latensi inferensi sekitar `2466–3295 µs`, `0` ditolak, `0` surat mati).
- **Penghitung total Railway per `2026-12-19T16:56:24Z`:** **`25.480` diterima** (`g00-b01`: `7.567`, `g00-b02`: `17.913`), **`0` ditolak**, **`2.704` duplikat**, dan **`0` surat mati**.
- **Rangkuman 5 percobaan OTA `I3` pada `g00-b02` (`1.0.0` → `1.0.1`, `1586` potongan):**
  - `ota-000001` (`75 ms`, `ota-ack-retry-v2`): `FAILED` di **`2/1586`** (`unduh_tidak_lengkap`).
  - `ota-000002` (`ota-ack-retry-v2`, tanpa *reset*): tertahan `OFFERED` (`0/1586`).
  - `ota-000011` (`240 ms`, `ota-ack-retry-v5`, [log](hasil/bukti_integrasi_I3_ota_5a_v5.log)): mulus **54 detik** hingga **`216/1586`**, lalu putus MQTT singkat (`offline_hilang`, duplikat naik **+7**), kembali daring `telemetri` tanpa melanjutkan OTA → `FAILED` (`unduh_tidak_lengkap`).
  - `ota-000014` (`480 ms`, `ota-ack-retry-v5`, sebelum *reset*, [log](hasil/bukti_integrasi_I3_ota_5a_jeda480.log)): tertahan `OFFERED` (`0/1586`), dibatalkan bersih oleh server setelah 55 detik.
  - `ota-000015` (`480 ms`, `ota-ack-retry-v5`, tepat sesudah tombol RST sesi `b6`, [log](hasil/bukti_integrasi_I3_ota_5a_b6_jeda480.log)): langsung merespons dalam **6,3 detik**, mulus **152 detik** hingga **`306/1586`** (**+42%** potongan, **2,8×** lebih lama), lalu kembali putus MQTT singkat (`offline_hilang`, duplikat QoS 1 melonjak **+31** vs **+2** saat telemetri biasa).
- **Akar masalah yang sudah terkonfirmasi (untuk tim Kelas 5A & penyempurnaan peladen 5C):**
  1. Setelah putus koneksi MQTT sekali saja (*reconnect* tanpa *reboot*, `alasan_state: telemetri`), *firmware* `g00-b02` berhenti merespons `ota/offer` dan tidak melanjutkan sesi unduhan sampai tombol RST ditekan (dugaan kuat: `subscribe` topik OTA tidak dipanggil ulang di dalam fungsi *reconnect*, atau *flag* OTA di RAM masih terkunci).
  2. Lonjakan duplikat QoS 1 **+31** saat streaming potongan + `ota/ack` + telemetri tiap 2 detik menunjukkan tekanan TCP/Wi-Fi pada *board* `g00-b02`. Solusi paling bersih: (a) dari sisi **5C**, tambahkan *flow control* berbasis ACK (jendela 1–4 potongan) di `platform/dasbor/src/main.rs` (**sudah dikerjakan, lihat bagian f**); (b) dari sisi **5A**, panggil ulang `subscribe` saat *reconnect* dan jeda sementara telemetri 2 detik selama status `DOWNLOADING` (panduan lengkap: [panduan integrasi 5A bagian 4A](kontrak/panduan_integrasi_kelas_5a.md)).

### f. Flow Control OTA Berbasis ACK & Uji Railway `ota-ack-window-v6` (20 Des 2026)
- **Implementasi (commit `c0a6819`):** peladen berlangganan `ota/ack` langsung dan menjaga paling banyak `jendela_ack` potongan tanpa ACK per perangkat (default `4`, `0` = mode lama). Potongan tanpa ACK dikirim ulang dengan batas waktu adaptif (`1,2–12 s`), jendela diperkecil saat ada kehilangan, dan pengiriman berhenti bila `90 s` tanpa ACK baru. Lulus 3 uji unit dan simulasi broker lokal (`cargo test -p dasbor -- --ignored`: 61 potongan, 3 hilang + 1 NAK, antrean perangkat maks 4).
- **Terdeploy di Railway** (`/api/ota/registri` melaporkan `ota-ack-window-v6`). Push ke `main` ikut me-*redeploy* broker sehingga kedua papan sempat tersambung ulang.
- **Hasil kampanye Railway** (log: `hasil/bukti_ota_railway_window_v6_b01.log`, `hasil/serial_ota_railway_window_v6_b01.log`, `hasil/bukti_integrasi_I3_ota_5a_window_v6.log`):
  - `ota-000018` (`g00-b01`, `1.4.0-rly-fail`): **LULUS**. `1005/1005` potongan dengan laju sekitar **5,6 potongan/detik**, **0 duplikat** QoS 1, `REBOOTING` → `SELF_TEST` → `ROLLED_BACK` (`self_test_gagal`), pulih daring pada `1.3.0-rly` slot B dalam **188,4 detik** (skenario identik `ota-000013` pada v5: 274,4 detik, **31% lebih cepat**).
  - `ota-000016` (`g00-b01`, percobaan pertama tepat setelah broker restart): papan putus koneksi 13 detik setelah `DOWNLOADING` (`3/1005`) dan baru kembali sekitar 15 menit kemudian; tertinggal `DOWNLOADING` (mandek) di D4. Penyebab pasti belum diketahui karena log serial belum direkam saat itu; setelah papan *boot* bersih uji ulang (`ota-000018`) lulus penuh.
  - `ota-000017` (`g00-b02`, `1.0.1`): tertahan **`OFFERED`** (`0/1586`), konsisten dengan akar masalah 1 (papan tersambung ulang setelah broker restart tanpa *reboot*). Perlu RST oleh tim 5A atau perbaikan *resubscribe* di firmware mereka.
- **Penghitung total Railway per `2026-12-20T11:10:30Z`:** **`42.200` diterima** (`g00-b01`: `9.779`, `g00-b02`: `32.421` — sedang **online** setelah *boot* `18:09 WIB`), **`0` ditolak**, **`3.184` duplikat**, dan **`0` surat mati**.

### g. Desain Presentasi PPT Platform Data (FigCraft, 20 Des 2026)
- Berkas *editable* [PPT Platform Data 5C FigCraft](desain_dasbor/PPT_Platform_Data_5C.figcraft) (`3` frame `1920×1080`, `434` node, `0` font hilang) selaras dengan template Canva *"Salinan dari PPT IOT"* dan palet GSM (`#82A865`, `#507848`, `#365232`, `#283327`, `#1F221F`).
- Hasil ekspor PNG siap pakai di [export ppt](desain_dasbor/export_ppt/): `3A` (Overview 4 pilar), `3B` (Menangkap & Memvalidasi: ACL, `V1`–`V8`, grafik surat mati `n=116`), dan `3C` (Menyimpan & Memantau: `11` tabel PostgreSQL 16 + `3` tangkapan layar live Railway).
- **Laporan periodik IEEE:** [laporan 20261217 PDF](hasil/laporan_20261217.pdf) sudah dibangun ulang memakai templat IEEE dua kolom terbaru (`4` halaman, `ERR=0`, `CITE=0`, `REF=0`, `OVERFULL=0`, SHA-256 `e5401ed6...be3681b`).

### h. Hasil Uji Integrasi OTA Lintas Kelas 5A–5C (20 Des 2026 Malam)
Setelah tim Kelas 5A memperbaiki penanganan *reconnect* MQTT pada firmware `g00-b02` (berdasarkan [ketentuan_program_firmware_5a.md](kontrak/ketentuan_program_firmware_5a.md)), seluruh tiga uji OTA lintas kelas di Railway **`ota-ack-window-v6`** (`jendela_ack=4`, `1.636` potongan) berhasil:
- **`I4` Rollback (`ota-000021`, [log](hasil/bukti_integrasi_I4_rollback_5a_window_v6_20261220.log)):** biner `iot5-p3-d3_v1.0.2-failtest-selftest.bin` (`1.674.528 B`, SHA-256 `b720dc10...`). Sempat putus MQTT **2×** (`183/1636` & `1483/1636`), lalu otomatis **`online/reconnect` dan lanjut mengunduh tanpa RST** → `VERIFYING` (`339,6 dtk`, `4,82 pot/dtk`) → `REBOOTING` → **`ROLLED_BACK` (`self_test_gagal`, `356,0 dtk`)** → terkonfirmasi kembali ke `fw=1.0.0`, Slot `A`.
- **`I3` Upgrade Sehat (`ota-000022`, [log](hasil/bukti_integrasi_I3_confirmed_5a_window_v6_20261220.log)):** biner `iot5-p3-d3_v1.0.1.bin` (`1.674.544 B`, SHA-256 `cb9dbeb2...`). `1636/1636` potongan tanpa 1× putus, `REBOOTING` (`319,4 dtk`, `5,12 pot/dtk`), dan boot aktif stabil di **`fw=1.0.1`, Slot `B`** (`335,8 dtk`). *Temuan audit:* pada jeda polling 3 dtk pascaboot, laporan `ota/status: IDLE` menimpa baris `ota_perangkat`/CSV menjadi `IDLE` (serupa `ota-000021` yang sempat tertimpa `IDLE` / `boot_gagal_watchdog` saat kembali ke Slot `A`); perbaikan di `ingestion` untuk menjaga status terminal dicatat sebagai tindak lanjut.
- **`I4` Anti-Downgrade (`ota-000023`, [log](hasil/bukti_integrasi_I4_downgrade_5a_window_v6_20261220.log)):** tawaran ulang `1.0.1` (`code=10001`, `allow_downgrade=false`) saat `g00-b02` aktif di `1.0.1` Slot `B` langsung ditolak **`FAILED` (`versi_turun`)**, **`0/1636` potongan**, dalam **`3,3 dtk`**.
- **Penghitung total Railway per `2026-12-20T14:42Z` (`21:42 WIB`):** **`63.618` diterima** (`g00-b01`: `11.835`, `g00-b02`: `51.783`), **`0` ditolak**, **`3.574` duplikat**, **`0` alarm aktif**, dan **`0` surat mati**. Status firmware saat snapshot: `g00-b01` = `1.3.0-rly` Slot `B` (`online/boot`); `g00-b02` = `1.0.1` Slot `B` (`offline_hilang/will`).

---

## 2. Matriks Status Komponen & Gerbang Integrasi

| Komponen / Gerbang | Status | Ringkasan Bukti / Catatan |
|---|---|---|
| Infrastruktur Lokal (Mosquitto, Rust, PostgreSQL) | **SELESAI** | `24/25` butir Tabel C.2 lulus; uji keamanan & reproduktibilitas lulus. |
| Uji Fisik ESP32-S3 Lokal (`g00-b01`) | **SELESAI** | SNTP, 100 inferensi TinyML *replay*, OTA `ota-000016` s.d. `ota-000018`. |
| Deploy & Uji E2E OTA Railway | **SELESAI** | `ota-ack-retry-v5`: `ota-000006`–`08`, `ota-000010`, `ota-000012` & `ota-000013` lulus; `ota-ack-window-v6` (flow control): `ota-000018` lulus (20 Des). |
| Desain Ulang Dasbor Light Bento | **SELESAI** | Commit `e14763d`; panel `D1`–`D6` tayang di Railway. |
| Laporan Format IEEE Dua Kolom | **SELESAI** | Commit `58e3e25`; `dok/laporan.pdf` (8 hlm) & templat otomatis (4 hlm). |
| Tangkapan Layar Dasbor Baru | **SELESAI** | Ketiga gambar di `dok/tangkapan_dasbor/` sudah bergaya *Light Bento* (D1–D3 dan D4/D5–D6 diambil 20 Des dari dasbor Railway). |
| Bangun Ulang PDF Periodik IEEE | **SELESAI** | `hasil/laporan_20261217.pdf` sudah dibangun ulang (4 hlm IEEE, 0 error, 0 overfull, SHA-256 `e5401ed6...`); tinggal uji ulang `alat/uji_keamanan_laporan.py` bila diperlukan. |
| Desain PPT Platform Data (FigCraft) | **SELESAI** | `desain_dasbor/PPT_Platform_Data_5C.figcraft` + 3 PNG (`3A`–`3C`) sesuai template Canva & GSM; sudah dimasukkan ke Canva (halaman 3–5) pada 20 Des 2026. |
| Tanda Tangan Pernyataan Integritas | **BELUM** | Perlu tanda tangan fisik/digital 3 anggota pada halaman Pernyataan Integritas `dok/laporan.pdf`. |
| Pembekuan Kontrak M2 | **PARSIAL** | Tersisa 2 kolom `[ISI]` di `kontrak/kontrak_mqtt_v1.0.md` (baris 38 & 40) dan status draf. |
| Integrasi `I1` (Koneksi & Skema Awal) | **PARSIAL** | `g00-b02` lolos `0` surat mati (`51.783+` pesan); `g00-b03`, pembekuan kontrak M2, dan berita acara belum selesai. |
| Integrasi `I2` (Telemetri Langsung ≥30 Menit) | **PARSIAL** | `g00-b02` sudah mengirim `51.783+` pesan mode *replay* (>30 mnt); mode langsung (*live*) & `g00-b03` belum berjalan. |
| Integrasi `I3` (OTA Sukses Papan 5A) | **LULUS** | `ota-000022` (`1636/1636`, `5,12 pot/dtk`, 0× putus) naik dari `1.0.0` Slot `A` → **`1.0.1` Slot `B`**. Catatan audit: status `ota_perangkat`/CSV tertimpa `IDLE` pascaboot. |
| Integrasi `I4` (OTA Gagal / *Rollback* Papan 5A) | **LULUS** | `ota-000021` (`ROLLED_BACK / self_test_gagal`, kembali ke `1.0.0` Slot `A`) & `ota-000023` (`FAILED / versi_turun`, `0/1636`, `3,3 dtk`). |
| Integrasi `I5` (Laporan Gabungan Sesi Integrasi) | **BELUM** | Menunggu data sesi `I2` `mode=live` terkumpul penuh (bukti pipeline tersedia di `hasil/laporan_20261217.pdf`). |
| Integrasi `I6` (Ketahanan Putus Koneksi & Deduplikasi) | **PARSIAL** | LWT `offline_hilang/will`, reconnect otomatis tanpa RST 2× saat `ota-000021`, dan deduplikasi QoS 1 (`3.574` terfilter) terbukti; berita acara belum dibuat. |
| Pembacaan Sensor Gas Nyata (`mode=live`) | **BELUM** | Membutuhkan modul larik sensor gas ADC eksternal nyata pada papan fisik. |
| Uji Hipotesis Antarperangkat (`T-STA-03`) | **BELUM** | Skrip statistik siap; butuh minimal 2 papan fisik berfirmware identik dengan ≥3 sampel non-sintetis per papan. |

---

## 3. Yang Masih Kurang & Panduan Langkah Lanjutan

### Kelompok A — Bisa Dikerjakan Mandiri oleh Tim 5C Sekarang
Langkah berikut tidak perlu menunggu Kelas 5A dan bisa diselesaikan langsung:

1. ~~**Perbarui 3 tangkapan layar dasbor Light Bento**~~ — **selesai 20 Des 2026.** Ketiga gambar di `dok/tangkapan_dasbor/` sudah bergaya *Light Bento* (D4 dan D5–D6 diambil tanpa bilah alamat dari dasbor Railway), dan `dok/laporan.pdf` sudah dikompilasi ulang (8 halaman, 0 error).
2. ~~**Bangun ulang laporan periodik otomatis dengan templat IEEE baru**~~ — **selesai 19 Des 2026** (`hasil/laporan_20261217.pdf` 4 halaman IEEE, `0` error, `0` overfull). Opsional sebelum pengumpulan akhir: jalankan ulang `alat/uji_keamanan_laporan.py` untuk verifikasi ulang `T-SEC-01..04` dan `T-REP-02`.
3. ~~**Masukkan desain 3 slide Platform Data ke presentasi Canva**~~ — **selesai 20 Des 2026.** Halaman 3–5 Canva *"Salinan dari PPT IOT"* sudah berisi slide Platform Data bergaya GSM (angka langsung dari Railway, istilah disederhanakan, tanpa garis bawah); keterangan halaman `Overview` juga dirapikan. Slide `Server OTA` dan `Analitik` masih bagian rekan sekelompok.
4. **Bubuhkan tanda tangan Pernyataan Integritas:**
   - Tambahkan tanda tangan fisik atau digital untuk **Muhammad Ma'ash Nursalim** (`2042241012`), **Muhammad Bintang Al Ghozali** (`2042241060`), dan **Felix Reinaldy Togarma** (`2042241070`) pada halaman Pernyataan Integritas di [dok/laporan.pdf](dok/laporan.pdf) sebelum pengumpulan akhir.

### Kelompok B — Membutuhkan Koordinasi Tim Kelas 5A / Perangkat Keras Tambahan
1. **Bekukan Kontrak M2 & Selesaikan `I1`:**
   - Sepakati 2 nilai `[ISI]` yang masih terbuka pada [kontrak MQTT v1.0](kontrak/kontrak_mqtt_v1.0.md):
     - Baris 38: jeda minimum pengiriman `event/alarm`.
     - Baris 40: mode pengiriman `ota/ack` (satu per potongan atau *batch*).
   - Ubah status *Draf* pada [kontrak MQTT v1.0](kontrak/kontrak_mqtt_v1.0.md) dan [kontrak OTA v1.0](kontrak/kontrak_ota_v1.0.md) menjadi versi beku final bersama Kelas 5A.
   - Pastikan papan kedua **`g00-b03`** ikut terhubung ke broker Railway dan kirim pesan valid pertama tanpa surat mati.
   - Susun dan tandatangani `kontrak/berita_acara_integrasi_I1.md`.
2. **Selesaikan `I3` (OTA Sukses pada Papan 5A):**
   - Dari sisi **5A**: panggil ulang `subscribe` `ota/offer` dan `ota/chunk` di setiap kejadian tersambung ke broker, kosongkan *flag* OTA setelah keadaan terminal atau *timeout* unduhan, pertahankan sesi `DOWNLOADING` bila `campaign_id` sama, dan pertimbangkan menjeda telemetri selama `DOWNLOADING`. Contoh kode Arduino/ESP-IDF dan cara uji mandiri ada di [panduan integrasi 5A bagian 4A](kontrak/panduan_integrasi_kelas_5a.md); kirimkan bagian ini ke tim 5A.
   - Dari sisi **5C**: *flow control* berbasis ACK **sudah terdeploy** di Railway (`ota-ack-window-v6`, `jendela_ack` default `4`, `0` = mode lama) dan lulus pada papan fisik `g00-b01` (`ota-000018`, lihat bagian 1f).
   - Setelah itu, tekan RST pada `g00-b02` dan jalankan ulang kampanye biner `iot5-p3-d3_v1.0.1.bin` (`1.0.1`) hingga **CONFIRMED** dan versi `1.0.1` tampil pada panel D2; arsipkan log dan buat `kontrak/berita_acara_integrasi_I3.md`.
3. **Selesaikan `I2` (Telemetri Mode Langsung ≥30 Menit) & `T-STA-03` (Uji Hipotesis Antarperangkat):**
   - Jalankan `g00-b02` dan `g00-b03` secara bersamaan minimal 30 menit dengan modul sensor gas ADC eksternal nyata (mode langsung / *live*) dan versi firmware identik (minimal 2 papan fisik, ≥3 sampel non-sintetis per papan).
   - Verifikasi keluaran uji hipotesis (*Mann–Whitney U* / *Kruskal–Wallis*, autokorelasi lag-1, *bootstrap* 95%, koreksi Bonferroni) dari `laporan_otomatis/tools/statistik.py`.
   - Buat `kontrak/berita_acara_integrasi_I2.md`.
4. **Selesaikan `I4` (OTA Gagal / *Rollback* Papan 5A) & `I6` (Ketahanan Putus Koneksi):**
   - Uji skenario kegagalan/penurunan versi dan pemulihan otomatis (*rollback*) pada papan Kelas 5A (`I4`).
   - Uji putus koneksi mendadak (LWT), *reconnect*, dan deduplikasi QoS 1 bersama Kelas 5A (`I6`).
   - Buat `kontrak/berita_acara_integrasi_I4.md` dan `kontrak/berita_acara_integrasi_I6.md`.
5. **Selesaikan `I5` (Laporan Gabungan) & Sinkronisasi Dokumen Akhir:**
   - Jalankan `laporan_otomatis/jalankan.sh` untuk rentang tanggal sesi gabungan `I2`–`I4`.
   - Perbarui angka, tabel, serta status `[PERLU VERIFIKASI]` pada [dok/laporan.tex](dok/laporan.tex), [README.md](README.md), dan dokumen ini; kompilasi ulang `dok/laporan.pdf`; terbitkan `kontrak/berita_acara_integrasi_I5.md`; lalu rapikan arsip akhir dan pastikan tidak ada kredensial yang ikut tersimpan.

---

## 4. Perintah Cepat Siap Pakai (Windows PowerShell)

```powershell
# 1. Kompilasi ulang laporan penugasan IEEE (dok/laporan.pdf)
& 'C:\Program Files\Git\bin\bash.exe' dok/kompilasi.sh

# 2. Bangun ulang laporan periodik otomatis (memerlukan PostgreSQL & Mosquitto lokal aktif)
& 'C:\Program Files\Git\bin\bash.exe' laporan_otomatis/jalankan.sh 2026-12-11 2026-12-17

# 3. Verifikasi ulang keamanan, reproduktibilitas, dan kebersihan kredensial (T-SEC-01..04, T-REP-02)
C:\Python314\python.exe alat\uji_keamanan_laporan.py

# 4. Periksa status repositori sebelum commit/push
git status -s
```
