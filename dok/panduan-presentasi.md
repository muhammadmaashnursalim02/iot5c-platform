# Panduan Presentasi, Kamus Dasbor & Antisipasi Q&A — Platform IoT Kelas 5C (Kelompok 7)

**Untuk Presentasi:** Senin, 21 Desember 2026  
**Tim Kelompok 7 (Kelas 5C):**
- **Muhammad Ma'ash Nursalim** (`2042241012`) — Fokus Teknis
- **Muhammad Bintang Al Ghozali** (`2042241060`) — Fokus Laporan
- **Felix Reinaldy Togarma** (`2042241070`) — Fokus Teori

**Tautan Produksi (Railway):**
- Dasbor Web (`D1`–`D6`): https://iot5c-platform-production.up.railway.app
- Broker MQTT Publik: `mqtt://roundhouse.proxy.rlwy.net:43571` (`allow_anonymous false`, tenant `uji`)
- Versi Peladen OTA Aktif: **`ota-ack-window-v6`** (kendali aliran *sliding window* berbasis ACK, default `jendela_ack=4`)

---

## 1. Alur Presentasi Singkat (6–8 Menit)

| Urutan | Bagian / Slide | Poin Kunci yang Disampaikan | Pembicara |
|---|---|---|---|
| 1 | **Overview Arsitektur** (`3A`) | 4 pilar Platform 5C: Broker Mosquitto ber-ACL → Layanan Ingestion Rust (validasi `V1`–`V8`) → PostgreSQL 16 (dedup DDL) → Dasbor Axum + Peladen OTA + Laporan Otomatis PDF. | Felix / Ma'ash |
| 2 | **Menangkap & Memvalidasi** (`3B`) | Topik 5 segmen `iot5/{tenant}/{device_id}/{kategori}/{subtopik}`, isolasi ACL `%u`, validasi deklaratif JSON Schema (`V1`–`V8`), batas `4096 B`, penampungan surat mati (`bytea`). | Felix |
| 3 | **Menyimpan & Memantau** (`3C`) | 11 tabel PostgreSQL 16 dengan `UNIQUE(device_id, msg_id)` untuk dedup QoS 1; 3 keadaan perangkat (daring, luring terencana, luring mendadak via LWT + pengawas 90 detik); tampilan Light Bento `D1`–`D6`. | Ma'ash |
| 4 | **Server OTA & Evolusi `v1 → v6`** | Siklus 10 keadaan OTA, partisi ganda `A/B`, lulus penuh pada `g00-b01` (5C) dan **`g00-b02` (5A Kel. 9)**: upgrade sehat `I3` (`ota-000022`), *rollback* otomatis `I4` (`ota-000021` bahkan saat 2× putus MQTT), dan anti-downgrade `I4` (`ota-000023`). | Ma'ash |
| 5 | **Analitik & Laporan Otomatis** | Seluruh angka PDF ditarik otomatis dari DB → `stat.json` → `gnuplot` → `pdflatex` (tanpa `-shell-escape`). Lulus uji keamanan `T-SEC-01..04` & reproduktibilitas `T-REP-02` (hash SHA-256 identik). | Bintang |
| 6 | **Demo Live & Status Jujur** | Buka dasbor Railway (`D1`–`D3`, `D5`–`D6`, `D4`), tunjukkan `63.618` pesan (`0` ditolak, `0` surat mati), `g00-b02` di **`v1.0.1` Slot `B`**, lalu tutup jujur dengan batas terbuka (`mode=live` sensor gas, `g00-b03`, `T-STA-03`, catatan `IDLE` overwrite di CSV, dan 2 nilai `[ISI]` kontrak M2). | Semua |

---

## 2. Angka Kunci Terverifikasi (Live per `2026-12-20T14:42Z` / `21:42 WIB`)

### A. Pengujian Lokal Terkendali (`2026-12-11` s.d. `2026-12-17`)
- **Penerimaan:** `1.281` diterima, `9` ditolak, `12` duplikat, `116` baris surat mati.
- **Latensi ujung ke ujung ($n=1.257$):** median **`767,65 ms`**, P95 **`1.268,46 ms`**.
- **Inferensi TinyML ESP32-S3 fisik (`g00-b01`, mode *replay*, $n=100$):** median **`46,00 µs`** (rentang `45–82 µs`).
- **Kueri agregasi SQL (`T-DB-03`):** **`1.555,56 ms`**.
- **OTA fisik lokal (`g00-b01`, `COM6`):** `ota-000016` (`CONFIRMED` `503/503`, ~28 dtk), `ota-000017` (`FAILED / versi_turun`), `ota-000018` (`ROLLED_BACK` otomatis).
- **Matriks Lampiran C.2:** **`24/25` LULUS** (hanya `T-STA-03` `BELUM` karena butuh ≥2 papan fisik berfirmware identik).

### B. Produksi Railway (Terbaru `2026-12-20T14:42Z` / `21:42 WIB`)
- **Total pesan diterima:** **`63.618`** (`g00-b01`: `11.835`; `g00-b02` Kelas 5A Kel. 9: **`51.783`**).
- **Pesan ditolak & surat mati:** **`0` ditolak**, **`0` surat mati**.
- **Alarm aktif:** **`0` aktif** (semua sistem normal dalam jendela 30 menit terakhir).
- **Duplikat QoS 1 terfilter idempoten:** **`3.574`** (`g00-b01`: `2.951`; `g00-b02`: `623`).
- **Status firmware & slot aktif sekarang:**
  - **`g00-b01`** (papan 5C): **`1.3.0-rly`**, **Slot `B`**, `online/boot`.
  - **`g00-b02`** (papan 1 Kelas 5A Kel. 9): **`1.0.1`**, **Slot `B`** *(naik dari `1.0.0` Slot `A` melalui `ota-000022`; status koneksi saat snapshot `21:42 WIB`: `offline_hilang/will` — periksa lagi saat demo)*.
- **Perbandingan OTA Railway pada `g00-b01` (`1.4.0-rly-fail`, `1.005` potongan × `1.024 B`):**
  - `ota-ack-retry-v5` (`ota-000013`, jeda tetap `260 ms`): **`274,4` dtk**, duplikat QoS 1 meningkat saat unduhan.
  - **`ota-ack-window-v6` (`ota-000018`, jendela `4` ACK): `188,4` dtk (~`5,6` pot/dtk), `0` duplikat QoS 1 (`31%` lebih cepat)**.

### C. Hasil Uji Integrasi Lintas Kelas 5A–5C (`g00-b02`, `ota-ack-window-v6`, `jendela_ack=4`, `1.636` potongan)

| Uji / Gerbang | Kampanye / Bukti | Status | Ringkasan Hasil Aktual |
|---|---|---|---|
| **`I1`** (Koneksi & Skema) | `g00-b02` (`51.783+` pesan) | **PARSIAL** | `g00-b02` lolos `0` surat mati & `0` ditolak; menunggu `g00-b03` & pembekuan 2 kolom `[ISI]` kontrak M2. |
| **`I2`** (Telemetri ≥30 mnt) | `g00-b02` mode *replay* | **PARSIAL** | `51.783+` pesan (>30 menit); `mode=live` sensor ADC eksternal & `g00-b03` belum. |
| **`I3`** (OTA Upgrade Sukses) | `ota-000022` (`v1.0.1.bin`, SHA `cb9dbeb2...`) | **LULUS** | `1636/1636` tanpa 1× putus, `REBOOTING` di `319,4 dtk` (`5,12 pot/dtk`), boot stabil di **`fw=1.0.1` Slot `B`** (`335,8 dtk`). *Catatan jujur:* laporan `IDLE` saat boot menimpa `ota_perangkat`/CSV menjadi `IDLE`. |
| **`I4`** (Rollback & Anti-Downgrade) | `ota-000021` (`v1.0.2-failtest`, SHA `b720dc10...`) + `ota-000023` (`v1.0.1` `code=10001`) | **LULUS** | `ota-000021`: 2× putus MQTT (`183` & `1483/1636`) lalu **`online/reconnect` lanjut otomatis tanpa RST** → `VERIFYING` (`339,6 dtk`, `4,82 pot/dtk`) → **`ROLLED_BACK` (`self_test_gagal`, `356,0 dtk`)** → balik ke `1.0.0` Slot `A`. `ota-000023`: **`FAILED` (`versi_turun`)**, **`0/1636`**, **`3,3 dtk`**. |
| **`I5`** (Laporan Gabungan) | `hasil/laporan_20261217.pdf` | **BELUM** | Bukti *pipeline* otomatis sudah terverifikasi (4 hlm IEEE, SHA-256); laporan gabungan `I2`–`I4` menunggu `I2` `mode=live`. |
| **`I6`** (Ketahanan & Dedup) | Log `ota-000021` + Railway | **PARSIAL / TERBUKTI** | LWT `offline_hilang/will`, reconnect otomatis tanpa RST 2× saat OTA berlangsung, dan deduplikasi QoS 1 (`3.574` terfilter, `0` duplikat baris DB) sudah terbukti; tinggal berita acara formal. |

---

## 3. Kamus Lengkap Istilah di Dasbor Web (`D1`–`D6`), Fungsi, & Kondisi Sekarang

### A. Bilah Atas & Samping
- **`Tampilkan data simulasi` (`synthetic`):** filter untuk menyertakan atau menyembunyikan pesan uji (`synthetic=true`). Perangkat fisik nyata wajib mengirim `synthetic=false`.
- **`PostgreSQL Terhubung`:** indikator bahwa API dasbor (Axum) berhasil membaca basis data PostgreSQL 16.
- **`Catatan Integritas`:** pengingat bahwa angka resmi laporan berasal dari basis data dan berkas statistik (`stat.json`), bukan salinan manual tangkapan layar.
- **`Muat Ulang Data`:** memicu pembacaan ulang `/api/ringkasan` secara manual.

### B. Tab 1 — `Armada & Inferensi` (`D1`, `D2`, `D3`)
- **`Perangkat Daring` (`X / Y`):** rasio perangkat yang berstatus `online` dibanding total perangkat terdaftar (`g00-b01`, `g00-b02`).
- **`pemberitahuan` vs `hilang kontak`:**
  - `pemberitahuan` (`offline/shutdown`): perangkat mematikan diri secara terencana dan mengirim pesan luring sendiri sebelum putus.
  - `hilang kontak` (`offline_hilang/will`): perangkat putus mendadak sehingga broker menerbitkan **LWT (*Last Will and Testament*)**, atau pengawas (*watchdog*) tidak melihat pesan baru selama `90` detik.
- **`Slot Aktif` (`A` / `B`):** partisi *flash* ESP32 yang sedang mengeksekusi firmware. Saat OTA masuk, firmware baru ditulis ke slot pasif (mis. dari `A` ke `B`), lalu ditukar saat reboot.
- **`Firmware Aktif`:** versi firmware yang dilaporkan perangkat saat ini (`fw_version`). **Kondisi sekarang (`21:42 WIB`):**
  - `g00-b01` (5C) = **`1.3.0-rly`** (Slot `B`)
  - `g00-b02` (5A) = **`1.0.1`** (Slot `B`, hasil upgrade `ota-000022`)
- **`Tren Inferensi`:** grafik dua metrik dari topik `telemetry/inference`:
  - **`Skor Maks (0..1)`:** keyakinan kelas teratas untuk model klasifikasi (mis. `g00-b01` → `etanol`), atau nilai konsentrasi **`ppm`** untuk model regresi (mis. `g00-b02` → `P3-ethylene_CO-ridge-i8-v1`).
  - **`Latensi Inferensi (µs)`:** waktu eksekusi model TinyML di mikrokontroler dalam mikrodetik.
- **`FW / Mode`:** menampilkan versi firmware dan sumber data: **`replay`** (cuplikan dataset acuan yang diputar di ESP32) atau **`live`** (pembacaan sensor ADC eksternal nyata).
- **`Ekspor JSON`:** mengunduh ringkasan live dasbor sebagai berkas JSON untuk arsip/audit.

### C. Tab 2 — `Penerimaan & Alarm` (`D5`, `D6`)
- **`Pesan Diterima` (`63.618`):** jumlah seluruh pesan sah yang lulus validasi `V1`–`V8` dan tersimpan di PostgreSQL.
- **`Pesan Ditolak` / `Surat Mati` (`0`):** pesan yang gagal validasi skema (`V1`–`V6`, ukuran > `4096 B`, `schema_version != "1.0"`, JSON rusak, atau `device_id` tidak cocok `username` MQTT). Tidak dihapus diam-diam, melainkan disimpan ke tabel `surat_mati` (kolom `bytea`) beserta alasan penolakannya untuk forensik.
- **`Duplikat Terfilter` (`3.574`):** pesan ulang dari pengiriman QoS 1 (*at-least-once*) saat jaringan seluler/hotspot tersendat. Otomatis dibuang secara idempoten oleh konstrain `UNIQUE(device_id, msg_id)` di PostgreSQL sehingga baris statistik tidak ganda.
- **`Laju Pesan 24 Jam`:** histogram dan tabel penerimaan, penolakan, duplikat, serta `% Tolak` per jam selama 24 jam terakhir.
- **`Alarm Aktif` (`0 Aktif`):** daftar kejadian dari topik `event/alarm` (tingkat `info`, `peringatan`, atau `kritis`) maupun pemicu ambang suhu **`40,0 °C`** dalam **`Jendela Aktif` `30 menit`** terakhir. Bila `0 Aktif`, kartu menampilkan status *Semua Sistem Normal*.
- **`Ekspor Log Kejadian CSV`:** mengunduh riwayat alarm/kejadian untuk lampiran audit.

### D. Tab 3 — `Kampanye OTA` (`D4`)
- **`Versi Firmware` vs `Kode Versi` (`fw_version_code`):** label teks untuk manusia (mis. `1.0.1`) dibanding angka monotonik untuk perbandingan otomatis anti-downgrade (mis. `10001`). Bila `allow_downgrade=false` dan `fw_version_code <= kode_berjalan`, perangkat menolak dengan `FAILED / versi_turun`.
- **`SHA-256`:** sidik jari kriptografi 64 karakter heksadesimal untuk menjamin file `.bin` yang diunggah dan tiap potongan yang ditulis ke *flash* tidak korup atau dimodifikasi.
- **`Potongan (B)`:** ukuran satu paket data biner per pesan `ota/chunk` (default **`1024 B`** mentah → ~`1,5 kB` setelah Base64 + JSON, aman di bawah batas `4096 B`).
- **`Izinkan turun versi (downgrade)` (`allow_downgrade`):** secara default **mati (`false`)** agar perangkat tidak bisa diturunkan ke firmware lama yang mungkin rentan.
- **`jendela_ack` (`ota-ack-window-v6`):** jumlah maksimum potongan tanpa `ota/ack` yang boleh melayang di jaringan per perangkat (default **`4`**). Menghindari banjir antrean Broker/ESP32 dan menjaga duplikat QoS 1 tetap minimal.
- **`Deteksi OTA Mandek`:** penanda otomatis jika suatu kampanye berada pada keadaan non-terminal lebih dari **`15 menit`**.
- **Arti 10 Keadaan OTA:**

| Keadaan | Arti Singkat |
|---|---|
| `IDLE` | Tidak ada kampanye OTA berjalan (keadaan awal / setelah selesai). |
| `OFFERED` | Server sudah mengirim manifes `ota/offer`, menunggu perangkat merespons. |
| `DOWNLOADING` | Perangkat sedang mengunduh potongan `ota/chunk` ke partisi pasif dan membalas `ota/ack`. |
| `VERIFYING` | Semua potongan diterima; perangkat menghitung SHA-256 total isi partisi pasif. |
| `READY_TO_BOOT` | Verifikasi hash total lulus; partisi pasif siap ditandai sebagai partisi boot berikutnya. |
| `REBOOTING` | Perangkat sedang restart menuju slot firmware baru. |
| `SELF_TEST` | Perangkat menyala di slot baru (status `PENDING_VERIFY`) dan menguji syarat kesehatan minimum. |
| `CONFIRMED` | *Self-test* lulus; partisi baru dikunci permanen (`esp_ota_mark_app_valid_cancel_rollback`). |
| `FAILED` | Kampanye gagal atau ditolak (mis. `versi_turun`, `hash_tidak_cocok`, `unduh_tidak_lengkap`). |
| `ROLLED_BACK` | *Self-test* gagal; perangkat otomatis kembali ke slot firmware lama yang sehat. |

- **Arti Keterangan / Alasan Gagal Umum:**
  - **`versi_turun`:** ditolak karena `fw_version_code <= versi_berjalan` saat `allow_downgrade=false` (contoh: `ota-000023`).
  - **`self_test_gagal`:** *self-test* di slot baru gagal sehingga memicu *rollback* (contoh: `ota-000021`).
  - **`rollback_selesai`:** perangkat sudah berhasil boot kembali di slot lama.
  - **`hash_tidak_cocok`:** SHA-256 potongan atau partisi total berbeda dengan manifes.
  - **`unduh_tidak_lengkap`:** unduhan terputus melewati batas `timeout_unduh_s`.
  - **`boot_gagal_watchdog`:** catatan yang sempat muncul pascarollback pada `ota-000021` saat laporan `IDLE` boot menimpa baris `ota_perangkat`.

---

## 4. Urutan Demo Live di Browser (2 Menit)

1. Buka **https://iot5c-platform-production.up.railway.app** (muat 5 menit sebelum giliran tampil).
2. **Tab `Armada & Inferensi` (`D1`–`D3`):**
   - Tunjukkan **`g00-b01`** (`1.3.0-rly`, Slot `B`) dan **`g00-b02`** (`1.0.1`, Slot `B`).
   - Filter grafik **D3** ke `g00-b02` (regresi `ppm`, `P3-ethylene_CO-ridge-i8-v1`) dan `g00-b01` (klasifikasi `etanol`).
3. **Tab `Penerimaan & Alarm` (`D5`–`D6`):**
   - Tunjukkan **`63.618` diterima**, **`0` ditolak**, **`0` surat mati**, **`0` alarm aktif**, dan **`3.574` duplikat** yang terfilter idempoten.
4. **Tab `Kampanye OTA` (`D4`):**
   - Sorot **`ota-000018`** (`g00-b01`, `1005/1005`, `ROLLED_BACK`, `188,4 dtk`, `0` duplikat).
   - Sorot **`ota-000021`** (`g00-b02`, rollback `1636/1636`, lanjut otomatis 2× reconnect), **`ota-000022`** (`g00-b02`, `1636/1636` → aktif di `1.0.1` Slot `B`), dan **`ota-000023`** (`FAILED / versi_turun`, `0/1636`, `3,3 dtk`).

---

## 5. Antisipasi Pertanyaan Dosen Berdasarkan Panduan Penugasan (11 Q&A)

1. **Mengapa Kelas 5C tidak melatih model TinyML sendiri?**
   - Sesuai pembagian tugas lintas kelas, Kelas 5A bertugas melatih model TinyML dan membaca sensor/menjalankan inferensi di tepi (*edge*), sedangkan Kelas 5C membangun **platform data, keamanan broker, manajemen OTA lintas partisi, dasbor pemantauan, dan pipeline laporan otomatis**. 5C tetap memvalidasi skema keluaran inferensi (`skor`, `label`, `nilai`, `latensi_inferensi_us`) serta menjalankan firmware uji di ESP32-S3.
2. **Bagaimana keamanan broker MQTT dan kredensial dijaga?**
   - Mosquitto dijalankan dengan `allow_anonymous false`, kredensial unik per perangkat, dan ACL ketat berbasis `%u` (perangkat hanya boleh menulis topiknya sendiri dan membaca `ota/offer` serta `ota/chunk` miliknya). Di sisi *ingestion*, aturan `V5` memastikan `username == {device_id}` topik `== device_id` JSON. Seluruh sandi disimpan di `.env` / variabel Railway — hasil pemindaian riwayat Git (`T-SEC-04`) menunjukkan `0` kebocoran kredensial.
3. **Apa bedanya pesan yang masuk `surat_mati` dengan `di_luar_rentang` (`V8`)?**
   - Pelanggaran struktur/keamanan (`V1`–`V6`: JSON rusak, >`4096 B`, versi skema salah, medan wajib hilang, ID tidak cocok) **ditolak** dan disimpan utuh (`bytea`) di tabel `surat_mati` agar tidak merusak data utama. Sebaliknya, pesan valid secara skema tetapi bernilai tidak wajar (`V8`: misalnya `skor` di luar `[0,1]`, `kelembapan_rh` di luar `[0,100]`, `suhu_c` di luar `[-40,125]`) **tetap disimpan** untuk audit dengan penanda `di_luar_rentang = true`, dan dikecualikan dari statistik laporan.
4. **Mengapa jumlah duplikat QoS 1 di Railway mencapai `3.574`? Apakah itu tanda kehilangan data?**
   - Bukan. QoS 1 menjamin *at-least-once delivery*, sehingga pengiriman ulang otomatis terjadi saat koneksi hotspot/seluler tersendat selama uji OTA awal (`v2`–`v5`). Di PostgreSQL, seluruh duplikat otomatis dibuang oleh `UNIQUE(device_id, msg_id)` tanpa menduplikasi baris `telemetri`. Setelah kami menerapkan *flow control* berbasis ACK (`ota-ack-window-v6`), kampanye `ota-000018` (`1.005` potongan) turun menjadi **`0` duplikat QoS 1** dan **31% lebih cepat**.
5. **Bagaimana sistem membedakan perangkat mati terencana vs mati mendadak?**
   - Tiga keadaan dipantau di tabel status perangkat: `online` (`state/online` saat `boot`/`reconnect`), `offline` terencana (`alasan: "shutdown"`), dan `offline_hilang` (broker otomatis menerbitkan **LWT** `alasan: "will"` jika koneksi putus tanpa pamit, ditambah pengawas periodik `90` detik bila tidak ada pesan masuk). Mekanisme ini terbukti langsung pada `ota-000021` saat `g00-b02` sempat putus 2× lalu pulih `online/reconnect`.
6. **Mengapa peladen OTA berevolusi dari `v1` hingga `ota-ack-window-v6`?**
   - Pengiriman tanpa kendali aliran membanjiri antrean ESP32 dan TCP lewat internet publik (selisih latensi jauh lebih besar dari LAN). `v6` memakai *sliding window* berbasis `ota/ack` (default `jendela_ack=4`): potongan berikutnya baru dikirim sesudah ACK diterima, *timeout* adaptif (`1,2–12 dtk`), dan pengiriman ulang otomatis. Hasilnya di `g00-b01`, durasi turun dari `274,4 dtk` (`v5`) menjadi **`188,4 dtk`** (`v6`, `0` duplikat), dan di `g00-b02` sukses mengirim `1.636/1.636` potongan walau sempat 2× putus MQTT.
7. **Bagaimana mekanisme keamanan OTA mencegah *brick* dan *downgrade*?**
   - Memakai skema partisi ganda `A/B` ESP32: firmware baru ditulis ke slot pasif dengan offset idempoten (`seq * chunk_size_byte`), diperiksa SHA-256 per potongan dan total, lalu diuji saat boot (`SELF_TEST` 3 syarat). Bila gagal seperti `ota-000021`, ESP32 otomatis memanggil *rollback* kembali ke slot lama (`1.0.0` Slot `A`). Bila ditawari versi ≤ berjalan saat `allow_downgrade=false` seperti `ota-000023`, perangkat menolak langsung (`FAILED / versi_turun`, `0` potongan) dalam `3,3 dtk`.
8. **Mengapa pada `/api/ota/registri.csv` baris `ota-000022` tertulis `IDLE`, padahal `g00-b02` sudah aktif di `1.0.1` Slot `B`?**
   - Itu temuan audit nyata saat uji malam 20 Desember: `ota-000022` menyelesaikan `1636/1636` potongan, reboot di `319,4 dtk`, lalu boot stabil di **`fw=1.0.1` Slot `B`**. Di antara jeda polling 3 detik (`14:07:22Z`–`14:07:25Z`), firmware 5A langsung menerbitkan `ota/status: IDLE` pascaboot sehingga kolom `ota_perangkat.keadaan` tertimpa `IDLE` (serupa `ota-000021` yang sempat berubah dari `ROLLED_BACK` ke `IDLE`). Perbaikan bersihnya adalah menjaga `ingestion` agar status terminal (`CONFIRMED`/`ROLLED_BACK`/`FAILED`) tidak ditimpa `IDLE` untuk `campaign_id` yang sama.
9. **Mengapa `mode=live` sensor gas, `g00-b03`, dan `T-STA-03` masih belum selesai?**
   - Sesuai integritas akademik, kami tidak memalsukan pembacaan sensor maupun hasil uji. Papan yang tersedia baru 1 papan 5C (`g00-b01`, polos) dan 1 papan 5A (`g00-b02`, mode *replay*). Uji hipotesis `T-STA-03` membutuhkan minimal 2 papan fisik berfirmware identik (`g00-b02` & `g00-b03`) dengan ≥3 sampel non-sintetis per papan. Skrip nonparametriknya (`Mann–Whitney U`, `Kruskal–Wallis`, autokorelasi lag-1, *bootstrap* 95%, koreksi Bonferroni) sudah siap pakai.
10. **Bagaimana menjamin angka laporan PDF tidak diketik manual dan aman dari injeksi LaTeX?**
    - Seluruh angka diambil otomatis dari PostgreSQL oleh `agregasi.py` → `statistik.py` (`stat.json` + SHA-256) → `bangkit_nilai.py` (`nilai.tex`) → `pdflatex` **tanpa `-shell-escape`**. Telah lolos `T-REP-02` (2× kompilasi menghasilkan hash identik) dan `T-SEC-01..03` (pengujian sanitasi karakter khusus LaTeX dan pemblokiran `\write18`).
11. **Bagaimana pembagian tugas di Kelompok 7?**
    - **Muhammad Ma'ash Nursalim (`2042241012`) — Fokus Teknis:** infrastruktur Mosquitto ACL, layanan *ingestion* Rust, skema PostgreSQL, deploy Railway, *server* OTA `v1`–`v6`, firmware uji `g00-b01`, dan pengujian lintas kelas 5A–5C.
    - **Muhammad Bintang Al Ghozali (`2042241060`) — Fokus Laporan:** laporan IEEE `dok/laporan.tex`, sinkronisasi bukti & tabel, templat laporan otomatis, dan dokumentasi presentasi.
    - **Felix Reinaldy Togarma (`2042241070`) — Fokus Teori:** dasar teori arsitektur IoT, kontrak MQTT/OTA v1.0, aturan validasi `V1`–`V8`, metodologi statistik (`T-STA-03`), dan integrasi materi presentasi.

---

## 6. Checklist Terakhir Malam Ini
- [ ] **Tanda tangan Pernyataan Integritas** di halaman [dok/laporan.pdf](laporan.pdf) untuk ketiga anggota Kelompok 7.
- [ ] Pastikan tab browser Railway, [dok/laporan.pdf](laporan.pdf), [hasil/laporan_20261217.pdf](../hasil/laporan_20261217.pdf), dan slide Canva sudah dibuka sebelum presentasi.
- [ ] *(Opsional)* Perbarui angka di `dok/laporan.tex` & kompilasi ulang `dok/laporan.pdf` jika masih ada waktu sebelum pengumpulan akhir.
- [ ] Sebelum `git push`, cek `git status` agar tidak ada `.env`, `broker/passwd`, atau `secrets.h` ikut ter-commit.
