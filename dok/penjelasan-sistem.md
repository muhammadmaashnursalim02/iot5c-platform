# Penjelasan Lengkap Platform IoT Kelas 5C (Kelompok 7)

Dokumen ini menjelaskan seluruh alur kerja proyek **Platform IoT Kelas 5C** dari awal hingga akhir secara ringkas, runtut, dan mudah dipahami, baik sebagai panduan belajar maupun bahan presentasi (*technical defense*).

---

## Identitas Proyek

- **Kelas / Kelompok:** Kelas 5C, Kelompok 7
- **Anggota:**
  - **Muhammad Ma'ash Nursalim** (2042241012) — Fokus Teknis
  - **Muhammad Bintang Al Ghozali** (2042241060) — Fokus Laporan
  - **Felix Reinaldy Togarma** (2042241070) — Fokus Teori
- **Institusi:** Departemen Teknik Instrumentasi, Fakultas Vokasi, Institut Teknologi Sepuluh Nopember
- **Alamat Dasbor Online:** https://iot5c-platform-production.up.railway.app
- **Cabang GitHub:** `main` (peladen OTA aktif `ota-ack-window-v6` dari commit `c0a6819`; lihat `git log` untuk commit terbaru)
- **Pelacak Status & Tugas Lanjutan:** [Status Proyek & Rencana Lanjutan](../STATUS-PROYEK.md)

---

## Gambaran Besar Alur Sistem (Ujung ke Ujung)

Dalam kolaborasi mata kuliah Teknologi IoT, **Kelas 5A** berfokus pada perangkat sensor *electronic nose* dan pemodelan AI, sedangkan **Kelas 5C** membangun seluruh **infrastruktur platform IoT ujung ke ujung** — mulai dari penerimaan data perangkat, penyimpanan aman, pemantauan dasbor, pembaruan *firmware* jarak jauh (OTA), sampai pembangkitan laporan evaluasi PDF otomatis.

```text
[ESP32-S3 Fisik]
   │  (Wi-Fi 2,4 GHz + Sinkronisasi SNTP + TinyML + MQTT QoS 1)
   ▼
[Broker MQTT: Eclipse Mosquitto]
   │  (Autentikasi sandi + ACL hak akses minimum + Last Will/LWT)
   ▼
[Layanan Ingestion: Rust]
   │  (Validasi JSON Schema V1–V8 + Pelacakan 3 keadaan + Deduplikasi)
   ├──► Gagal validasi (V1–V6) ──► [Tabel Surat Mati] (audit kesalahan)
   ▼
[Basis Data: PostgreSQL 16]
   │  (11 tabel inti + DDL kunci unik + 5 indeks sekunder)
   ├──► [Dasbor Web Axum (Panel D1–D6) & Peladen OTA] ──► Tayang di Railway
   └──► [Rantai Laporan Otomatis] ──► SQL → Statistik → Gnuplot → PDF IEEE
```

---

## Tahap 1 — Lapisan Perangkat Fisik (Edge ESP32-S3)

Di ujung lapangan, sistem menggunakan papan fisik **ESP32-S3** (QFN56, revisi v0.2, 240 MHz, Flash 16 MB, PSRAM 8 MB, port serial `COM6`) yang terhubung melalui Wi-Fi 2,4 GHz ke broker. Tugas utamanya ada tiga:

1. **Sinkronisasi Waktu (SNTP UTC):** setiap pesan diberi stempel waktu standar agar peladen dapat menghitung kelatenan pengiriman dari perangkat ke basis data.
2. **Inferensi Lokal (*On-Chip* TinyML):** perangkat menjalankan inferensi langsung di *chip* (mode *replay* pada uji papan polos). Dari **100 kali eksekusi**, waktu inferensi tercatat dengan **median 46,00 µs** (rentang 45–82 µs), disertai pembacaan suhu internal *chip*.
3. **Pengiriman Andal & Deteksi Putus Koneksi:** data dikirim memakai **MQTT QoS 1** (menjamin pesan minimal sampai satu kali) dan dilengkapi fitur **Last Will and Testament (LWT)** sehingga jika perangkat mati mendadak atau dicabut dayanya, broker langsung mengumumkan status luring mendadak.

---

## Tahap 2 — Komunikasi & Keamanan Broker (Eclipse Mosquitto)

Seluruh lalu lintas perangkat dan peladen melewati **Eclipse Mosquitto 2.1.4** (port `1884` lokal atau TCP Proxy di Railway) mengikuti [dokumen kontrak MQTT v1.0](../kontrak/kontrak_mqtt_v1.0.md) (Lampiran A):

- **Pola topik 5 segmen terstruktur:** `iot5/{tenant}/{perangkat}/{kategori}/{subtopik}` untuk memisahkan telemetri, status perangkat, kejadian/alarm, serta kendali OTA.
- **Keamanan hak akses minimum (ACL):** akses anonim dinonaktifkan; setiap perangkat masuk memakai akun dan sandi ter-hash, hanya diizinkan menulis pada ruang topiknya sendiri, dan hanya boleh membaca topik distribusi OTA. Hak mengirim paket OTA dibatasi khusus untuk akun layanan `platform5c`.

---

## Tahap 3 — Penerimaan, Validasi Deklaratif, & Basis Data (Rust + PostgreSQL 16)

Pesan dari broker diterima secara asinkron oleh layanan **Ingestion Rust** (`tokio`, `rumqttc`, `sqlx`), lalu disaring sebelum disimpan ke **PostgreSQL 16**:

1. **Validasi Skema JSON Deklaratif (`V1`–`V8`):** memeriksa keabsahan format JSON, versi skema (`1.0`), kelengkapan sembilan medan wajib, kecocokan identitas perangkat dengan topik, dan batas ukuran maksimal **4096 byte**.
   - Jika melanggar `V1`–`V6`: pesan tidak dibuang diam-diam, melainkan disimpan utuh ke **tabel surat mati** beserta alasan penolakan, topik asal, versi skema, dan waktu terima untuk kebutuhan audit.
   - Jika nilai angka melampaui kewajaran (`V8`): pesan tetap disimpan pada tabel telemetri dengan penanda status *di luar rentang* agar otomatis tersaring keluar dari statistik laporan.
2. **Deduplikasi QoS 1 di Tingkat DDL (`V7`):** karena QoS 1 dapat mengirim ulang paket saat jaringan terputus, PostgreSQL menerapkan batasan keunikan komposit `(identitas perangkat, identitas pesan)` menggunakan klausa `ON CONFLICT DO NOTHING`. Paket ulangan otomatis ditolak tanpa menciptakan baris ganda dan dihitung sebagai pesan duplikat.
3. **Pelacakan Tiga Keadaan Perangkat:** sistem membedakan perangkat yang **daring**, **luring terencana** (mati normal), dan **luring mendadak** (melalui LWT atau pengawas periodik setiap 5 detik dengan ambang batas hilang koneksi 90 detik).
4. **Struktur Tabel & Indeks Basis Data:** terdapat **11 tabel inti** (perangkat, riwayat status perangkat, telemetri, kejadian, surat mati, penghitung, firmware, kampanye OTA, pembaruan OTA perangkat, pengakuan potongan OTA, dan riwayat status OTA) serta **5 indeks sekunder** yang mempercepat kueri agregasi, dasbor, alarm, surat mati, dan linimasa OTA. Eksekusi kueri agregasi SQL (`T-DB-03`) selesai dalam **1555,56 ms**.

---

## Tahap 4 — Pembaruan Firmware Jarak Jauh (OTA Partisi Ganda A/B)

Agar perangkat di lapangan dapat diperbarui tanpa kabel dan tetap aman jika *firmware* baru bermasalah, sistem menerapkan protokol Lampiran B ([dokumen kontrak OTA v1.0](../kontrak/kontrak_ota_v1.0.md)) menggunakan skema partisi ganda **`app0` (slot A)** dan **`app1` (slot B)** masing-masing 3 MB:

1. Operator mengunggah berkas biner `.bin` lewat dasbor; peladen menghitung hash **SHA-256** penuh dan memecahnya menjadi potongan **2048 byte** (tersandi Base64 beserta *checksum* tiap potongan).
2. ESP32-S3 mengunduh potongan secara idempoten berbasis *offset* ke **slot pasif** (tanpa mengganggu program yang sedang berjalan), memverifikasi SHA-256 penuh, lalu melakukan *reboot* ke slot baru.
3. Setelah menyala, perangkat menjalankan **uji mandiri** (pembacaan suhu internal *chip*, inferensi vektor acuan TinyML, dan koneksi Wi-Fi/MQTT). Jika lulus, slot dikunci sebagai valid (`CONFIRMED`); jika gagal, perangkat otomatis melakukan ***rollback*** kembali ke versi sehat sebelumnya.

**Tiga pengujian fisik nyata yang sudah lulus di ESP32-S3 (`COM6`):**

| Kampanye | Skenario | Hasil Terukur |
|---|---|---|
| `ota-000016` | Pembaruan sukses lintas partisi | Naik dari `1.2.3` (slot A) ke `1.3.0-hw` (slot B), 503/503 potongan, status **`CONFIRMED`** dalam sekitar 28 detik. |
| `ota-000017` (`T-OTA-06`) | Penolakan penurunan versi | Tawaran `1.2.3` saat sudah berjalan di `1.3.0-hw` langsung ditolak (**`FAILED`**, alasan penurunan versi, 0/503 potongan). |
| `ota-000018` (`T-OTA-04`) | Uji mandiri gagal & *rollback* fisik | Biner uji `1.4.0-failtest` diunduh 503/503 ke slot A, gagal uji mandiri, lalu otomatis ***rollback*** kembali ke `1.3.0-hw` (slot B). |

**Tiga pengujian E2E OTA pada peladen produksi Railway (`ota-ack-retry-v5`, papan `g00-b01`, 18 Des 2026):**

| Uji | Kampanye | Skenario | Hasil Terukur |
|---|---|---|---|
| Uji 1 | `ota-000006` | Pembaruan A ke B lewat internet | `1.2.3` (slot A) → `1.3.0-rly` (slot B), 1005/1005 potongan, **`CONFIRMED`** dalam 379,6 detik. |
| Uji 2 | `ota-000007` & `ota-000008` | Penolakan penurunan versi | Tawaran `1.2.3` saat aktif `1.3.0-rly` ditolak (**`FAILED`**, alasan penurunan versi, 0/1005 potongan). |
| Uji 3 | `ota-000010` | *Rollback* otomatis lewat internet | Biner `1.4.0-rly-fail` diunduh 1005/1005, gagal uji mandiri (`self_test_gagal` → `rollback_selesai`), **`ROLLED BACK`**, dan pulih daring di `1.3.0-rly` (slot B) dalam 318,4 detik. |

Uji ulang pada `19 Des 2026` kembali lulus penuh pada `g00-b01`: `ota-000012` (anti penurunan versi, **4,3 detik**) dan `ota-000013` (*rollback* otomatis `1005/1005`, **274,4 detik**, kembali daring di `1.3.0-rly` slot B). Penghitung total Railway per `2026-12-19T16:56:24Z` mencatat **25.480 diterima** (`g00-b01`: 7.567, `g00-b02`: 17.913), **0 ditolak**, **2.704 duplikat**, dan **0 surat mati**.

**Flow control berbasis ACK (`ota-ack-window-v6`, aktif di Railway sejak 20 Des 2026):** peladen tidak lagi mengirim seluruh potongan sekaligus. Per papan, paling banyak **4 potongan** boleh belum dikonfirmasi `ota/ack`; potongan berikutnya baru dikirim setelah ACK masuk. Potongan tanpa ACK dikirim ulang dengan batas waktu adaptif (dihitung dari waktu bolak-balik ACK), dan jendela diperkecil saat ada kehilangan. Tujuannya agar antrean papan yang lambat (seperti `g00-b02`) tidak pernah meluap.

| Kampanye Railway | Papan | Hasil |
|---|---|---|
| `ota-000018` | `g00-b01` | Biner `1.4.0-rly-fail` diunduh **1005/1005** dengan laju sekitar **5,6 potongan/detik**, **0 duplikat** QoS 1, gagal uji mandiri sesuai rancangan, lalu pulih ke `1.3.0-rly` slot B dalam **188,4 detik** (skenario identik pada v5: 274,4 detik). |
| `ota-000016` | `g00-b01` | Percobaan pertama setelah broker Railway restart: papan putus koneksi 13 detik setelah unduhan mulai (3/1005). Setelah papan *boot* bersih, uji diulang sebagai `ota-000018` dan lulus. |
| `ota-000017` | `g00-b02` | Tertahan `OFFERED`: papan tersambung ulang tanpa *reboot* dan firmware 5A belum berlangganan ulang topik OTA. Perbaikan diminta pada [panduan integrasi 5A bagian 4A](../kontrak/panduan_integrasi_kelas_5a.md). |

---

## Tahap 5 — Dasbor Web Operasional (Panel D1–D6), Desain Ulang, & Deploy Railway

Peladen **Axum (Rust)** menyajikan API sekaligus antarmuka web di folder [dasbor web](../dasbor_web/) yang memenuhi seluruh enam panel wajib:

- **D1:** Status armada perangkat (daring, luring terencana, dan luring mendadak).
- **D2:** Versi *firmware* aktual berdasarkan laporan telemetri/status nyata (bukan sekadar data unggahan).
- **D3:** Deret waktu inferensi lengkap dengan sakelar penyaring data sintetis.
- **D4:** Kemajuan potongan OTA per perangkat beserta deteksi perangkat mandek.
- **D5:** Kesehatan penerimaan pesan dan rincian catatan surat mati.
- **D6:** Alarm aktif dan riwayat kejadian.

**Langkah penyempurnaan dan perilisan yang telah dilakukan:**

1. Menghubungkan **FigCraft MCP** dan menyusun *mockup* 3 layar bergaya *Light Bento* yang terang, rapi, dan mudah dibaca operator.
2. Membersihkan seluruh label teks antarmuka agar natural (bebas kode bergaris bawah) dan memasang 7 aset ilustrasi khusus pada folder aset dasbor.
3. Menerapkan desain ke berkas web (`index.html`, `style.css`, `app.js`), memverifikasi seluruh elemen `D1`–`D6` di peramban, lalu merilisnya secara *online* di **Railway** bersama layanan `Postgres`, `mosquitto`, dan `ingestion`.

---

## Tahap 6 — Rantai Laporan Otomatis, Keamanan, & Format Jurnal IEEE

Agar angka evaluasi tidak diketik manual dan dapat diaudit ulang, laporan dibangkitkan secara deterministik melalui satu perintah ([skrip pembangkit laporan otomatis](../laporan_otomatis/jalankan.sh)):

1. **Agregasi SQL:** menarik data sesuai rentang tanggal pengamatan (contoh periode `2026-12-11` s.d. `2026-12-17`: **1281 diterima**, **9 ditolak**, **12 duplikat**, laju penolakan **0,69%**, **116 catatan surat mati**, median kelatenan **767,65 ms** dan P95 **1268,46 ms** dari 1257 sampel SNTP, serta **18 kampanye OTA**).
2. **Skrip Statistik Python:** menghitung seluruh metrik deterministik (termasuk kesiapan uji hipotesis *Mann–Whitney U* / *Kruskal–Wallis*, autokorelasi lag-1, *bootstrap* 95%, dan koreksi Bonferroni) ke berkas statistik JSON disertai hash **SHA-256**.
3. **Grafik Vektor (`gnuplot`):** menggambar seluruh grafik evaluasi secara otomatis; label sumbu pada [skrip grafik alasan penolakan](../laporan_otomatis/gnuplot/alasan_penolakan.gp) dan [skrip grafik sebaran inferensi](../laporan_otomatis/gnuplot/inferensi_sebaran.gp) dibersihkan dari garis bawah saat dirender tanpa mengubah data sumber maupun hash statistik.
4. **Kompilasi LaTeX Aman (`pdflatex -no-shell-escape`):** menyuntikkan angka lewat berkas nilai perantara tanpa risiko eksekusi perintah berbahaya. Pengujian keamanan dan reproduktibilitas (`T-SEC-01..04` dan `T-REP-02`) dinyatakan lulus.
5. **Format Jurnal IEEE Dua Kolom:** [sumber laporan utama](laporan.tex) → [laporan utama PDF](laporan.pdf) (8 halaman) dan [templat laporan otomatis](../laporan_otomatis/templat/laporan.tex) telah diformat ke tata letak IEEE dua kolom tanpa garis bawah, lengkap dengan Metadata `T-REP-03`, Matriks Lampiran C, Pernyataan Integritas, Daftar Pustaka IEEE, dan Lampiran A audit satu kolom penuh. Seluruh perubahan telah dirapikan dan didorong ke GitHub (`58e3e25`).

---

## Tahap 7 — Ringkasan Status Jujur Proyek

| Status | Cakupan |
|---|---|
| **Selesai & Terverifikasi** | **24 dari 25 butir Tabel C.2 LULUS:** broker Mosquitto ber-ACL, layanan *ingestion* & validasi Rust (`V1`–`V8`), PostgreSQL 16 + deduplikasi DDL, dasbor Axum Light Bento (`D1`–`D6`) tayang di Railway, uji fisik 1 papan ESP32-S3 lokal (SNTP, 100 inferensi TinyML *replay*, OTA sukses, tolak penurunan versi, dan *rollback* fisik), uji E2E OTA produksi Railway (`ota-ack-retry-v5`, lalu `ota-ack-window-v6` dengan flow control berbasis ACK), uji keamanan & reproduktibilitas laporan, serta laporan PDF format IEEE tanpa garis bawah. |
| **Sedang Berjalan / Parsial** | Integrasi awal lintas kelas: papan 1 Kelas 5A (`g00-b02`) sudah terhubung stabil ke Railway untuk telemetri (**17.913 pesan diterima**, **0 ditolak**, **0 surat mati**, mode *replay*, model `P3-ethylene_CO-ridge-i8-v1`). Uji OTA `I3` mencapai **`216/1586`** pada `jeda_ms=240` (`ota-000011`) dan **`306/1586`** pada `jeda_ms=480` (`ota-000015`) sebelum terputus singkat akibat lonjakan duplikat QoS 1 (+31); setelah tersambung kembali *board* tidak memanggil ulang *subscribe* OTA sampai tombol RST ditekan. Sisi 5C sudah menambahkan flow control (`ota-ack-window-v6`); yang tersisa adalah perbaikan *resubscribe* di firmware 5A (`ota-000017` masih tertahan `OFFERED`). |
| **Belum / `[PERLU VERIFIKASI]`** | 1) Pembacaan larik sensor gas ADC eksternal nyata (mode langsung); 2) Uji hipotesis antarperangkat (`T-STA-03`) dengan minimal 2 papan fisik berfirmware identik; 3) Pembekuan 2 kolom `[ISI]` kontrak M2, koneksi papan kedua `g00-b03`, dan penuntasan `I1`–`I6` beserta berita acara; 4) Tugas mandiri tersisa: bangun ulang PDF periodik memakai templat IEEE terbaru dan bubuhkan tanda tangan Pernyataan Integritas (tangkapan layar *Light Bento* sudah diperbarui). Lihat rincian urutan langkah pada [Status Proyek & Rencana Lanjutan](../STATUS-PROYEK.md). |
