# Persiapan Demo — Platform IoT Kelas 5C (Kelompok 7)

Dokumen ini berisi tiga bagian: rangkuman butir panduan penugasan yang sudah dipenuhi, daftar pertanyaan dasar yang mungkin muncul beserta jawabannya, dan langkah demo dari malam sebelumnya sampai sesi tanya jawab selesai.

- **Dasbor produksi:** https://iot5c-platform-production.up.railway.app
- **Broker MQTT publik:** `roundhouse.proxy.rlwy.net:43571` (tenant `uji`, tanpa akses anonim)
- **Versi peladen OTA:** `ota-ack-window-v6`
- **Angka terakhir (20 Des 2026 malam):** `64.573` pesan diterima, `0` ditolak, `3.577` duplikat terfilter, `0` surat mati. `g00-b01` daring di `1.3.0-rly` slot B; `g00-b02` luring (papan 5A dimatikan) di `1.0.1` slot B.

> Angka di dasbor terus bertambah selama papan menyala. Saat demo, bacakan angka yang tampil di layar, bukan angka di dokumen ini.

---

## 1. Rangkuman Kesesuaian dengan Panduan Penugasan

Rujukan bagian di bawah mengikuti nomor yang dikutip di laporan dan README (Lampiran A, B, C, Bagian 15.2, Listing 15.2, Bagian 17.5).

### 1.1 Komponen wajib Kelas 5C

| Butir panduan | Yang dibuat | Status |
|---|---|---|
| Broker MQTT dengan autentikasi dan ACL per perangkat | Mosquitto 2.1.4, `allow_anonymous false`, satu akun per perangkat, ACL pola `%u` (perangkat hanya boleh menulis topiknya sendiri) | Selesai |
| Kontrak topik dan muatan (Lampiran A) | Topik `iot5/{tenant}/{device_id}/{kategori}/{subtopik}`, JSON skema `1.0`, QoS 1, LWT, `state/online` retained ([kontrak MQTT v1.0](../kontrak/kontrak_mqtt_v1.0.md)) | Selesai, tetapi 2 kolom `[ISI]` belum dibekukan |
| Ingestion dan validasi deklaratif | Layanan Rust, aturan `V1`–`V8`, batas `4096 B`, pesan gagal disimpan utuh di tabel surat mati | Selesai |
| Basis data | PostgreSQL 16, 11 tabel, `UNIQUE(device_id, msg_id)` untuk deduplikasi QoS 1 | Selesai |
| Tiga keadaan perangkat | Daring, luring terencana (`shutdown`), luring mendadak (LWT `will` atau pengawas 90 detik) | Selesai |
| Dasbor `D1`–`D6` | Axum + web *Light Bento*, tayang di Railway | Selesai |
| Peladen OTA (Lampiran B) | Manifes, potongan Base64, SHA-256, anti-downgrade, 10 keadaan OTA, kendali aliran berbasis ACK (`v6`) | Selesai |
| Firmware uji ESP32-S3 | Partisi ganda `app0`/`app1`, SNTP, uji mandiri, rollback | Selesai di papan `g00-b01` |
| Laporan otomatis | `agregasi.py` → `statistik.py` → `nilai.tex` → gnuplot → `pdflatex` tanpa `-shell-escape`, satu perintah | Selesai |
| Laporan penugasan IEEE | [dok/laporan.pdf](laporan.pdf), 8 halaman, kompilasi bersih | Selesai, tanda tangan belum |
| README tujuh butir wajib (Bagian 15.2) | Identitas dan peran, perintah tunggal, versi alat, peta berkas ke angka laporan, butir terbuka, daftar `[PERLU VERIFIKASI]`, pernyataan kredensial | Selesai |
| Struktur folder (Listing 15.2) | `platform/`, `broker/`, `dasbor_web/`, `alat/`, `laporan_otomatis/`, `hasil/`, `dok/` | Selesai |
| Pernyataan integritas (Bagian 17.5) | Ada di laporan: pembagian kerja, asal angka, butir belum selesai, kebersihan kredensial | Isi lengkap, tanda tangan belum |

### 1.2 Matriks pengujian Kelas 5C (Lampiran C Tabel C.2): 24 dari 25 lulus

| Kelompok | Kode | Hasil |
|---|---|---|
| Validasi ingestion | `T-ING-01` s.d. `T-ING-05` (bukan JSON, versi skema salah, medan hilang, ID beda, > 4096 B) | Lulus |
| MQTT | `T-MQTT-04` deduplikasi QoS 1 | Lulus |
| Basis data | `T-DB-01` s.d. `T-DB-03` (kunci unik, filter mode/sintetis, kueri berjendela 1.555,56 ms) | Lulus |
| Dasbor | `T-DSH-01` s.d. `T-DSH-03` (tiga keadaan, versi dari telemetri, OTA mandek terdeteksi) | Lulus |
| OTA | `T-OTS-01` s.d. `T-OTS-03` (CONFIRMED, tolak downgrade, rollback, hash konsisten, riwayat gagal tercatat) | Lulus |
| Statistik | `T-STA-01`, `T-STA-02` | Lulus |
| Statistik antarperangkat | `T-STA-03` | **Belum** (butuh 2 papan berfirmware sama) |
| Reproduktibilitas | `T-REP-01` s.d. `T-REP-03` (hash `stat.json` identik pada dua kali jalan) | Lulus |
| Keamanan laporan | `T-SEC-01` s.d. `T-SEC-04` (karakter LaTeX, `\write18`, tanpa shell escape, 0 rahasia di Git) | Lulus |

### 1.3 Integrasi lintas kelas 5A–5C (Lampiran C Tabel C.3)

| Sesi | Status | Bukti singkat |
|---|---|---|
| `I1` Koneksi dan skema | Parsial | `g00-b02` 51.783 pesan, 0 surat mati; `g00-b03` dan pembekuan kontrak belum |
| `I2` Telemetri ≥ 30 menit | Parsial | Lebih dari 30 menit mode *replay*; mode langsung belum |
| `I3` OTA sukses | **Lulus** | `ota-000022`: `1.0.0` → `1.0.1` slot B, 1636/1636 potongan |
| `I4` OTA gagal | **Lulus** | `ota-000021` rollback; `ota-000023` tolak turun versi dalam 3,3 detik |
| `I5` Laporan gabungan | Belum | Menunggu data `I2` mode langsung |
| `I6` Ketahanan | Parsial | LWT, sambung ulang tanpa RST 2×, 3.577 duplikat terfilter; berita acara belum |

### 1.4 Yang belum selesai (sampaikan dengan jujur)

1. Sensor gas nyata (mode langsung): papan diuji polos, data inferensi masih mode *replay*.
2. `T-STA-03`: baru ada satu papan per kelompok, belum dua papan berfirmware sama.
3. Papan kedua 5A (`g00-b03`), berita acara integrasi, dan pembekuan 2 kolom `[ISI]` kontrak MQTT.
4. Temuan audit: status `IDLE` dari papan sesaat setelah boot menimpa status akhir kampanye OTA di tabel `ota_perangkat`.
5. Dasbor dan API OTA belum punya login; broker publik belum memakai TLS (lihat pertanyaan 22 dan 23).
6. Tanda tangan Pernyataan Integritas di `dok/laporan.pdf`.

---

## 2. Kemungkinan Pertanyaan Dasar dan Jawabannya

### A. Konsep IoT dan MQTT

1. **Apa itu MQTT, kenapa dipakai?**
   Protokol *publish/subscribe* yang ringan. Perangkat tidak berbicara langsung ke server, tetapi ke broker. Cocok untuk mikrokontroler karena header kecil dan koneksi tetap terbuka.
2. **Apa beda broker, publisher, dan subscriber?**
   Publisher mengirim pesan ke topik (ESP32). Broker menerima dan meneruskan (Mosquitto). Subscriber berlangganan topik (layanan ingestion).
3. **Apa itu QoS 0, 1, 2? Kenapa pilih QoS 1?**
   QoS 0 dikirim sekali tanpa jaminan. QoS 1 dijamin sampai minimal sekali, tetapi bisa dobel. QoS 2 tepat sekali, tetapi butuh empat langkah jabat tangan dan lebih lambat. Kami pilih QoS 1, lalu dobelnya dibuang di basis data dengan `UNIQUE(device_id, msg_id)`.
4. **Apa itu LWT (*Last Will and Testament*)?**
   Pesan "wasiat" yang dititipkan perangkat ke broker saat terhubung. Jika perangkat putus tanpa pamit, broker menerbitkannya, sehingga dasbor tahu perangkat hilang (`offline_hilang`, alasan `will`).
5. **Apa itu pesan *retained*?**
   Pesan terakhir di suatu topik yang disimpan broker dan langsung dikirim ke pelanggan baru. Dipakai pada `state/online` agar status terakhir perangkat langsung terlihat.
6. **Apa fungsi *keep alive*?**
   Interval "detak jantung" klien ke broker. Firmware uji memakai 20 detik. Jika broker tidak menerima apa pun sekitar 1,5 kali interval itu, koneksi dianggap putus dan LWT diterbitkan.
7. **Bagaimana struktur topiknya?**
   `iot5/{tenant}/{device_id}/{kategori}/{subtopik}`, misalnya `iot5/uji/g00-b01/telemetry/inference`. Lima segmen ini memudahkan ACL dan langganan dengan wildcard `+`.

### B. Pembagian kerja dan arsitektur

8. **Apa tugas Kelas 5C dan apa tugas Kelas 5A?**
   5A membuat perangkat: sensor, model TinyML, inferensi di ESP32. 5C membuat platform data: broker, validasi, basis data, dasbor, OTA, dan laporan otomatis.
9. **Jelaskan alur data dari sensor sampai dasbor.**
   ESP32 menerbitkan JSON ke broker, lalu ingestion Rust memvalidasi `V1`–`V8`. Pesan sah masuk PostgreSQL, pesan gagal masuk surat mati. Dasbor Axum membaca PostgreSQL dan menampilkannya di `D1`–`D6`.
10. **Kenapa memakai Rust untuk ingestion?**
    Cepat, aman memori, dan asinkron (`tokio`). Layanan ini berjalan terus-menerus, jadi kestabilan lebih penting daripada kemudahan menulis skrip.
11. **Kenapa PostgreSQL, bukan basis data deret waktu khusus?**
    Butuh batasan unik untuk deduplikasi, relasi antar tabel (perangkat, kampanye OTA, potongan), dan kueri SQL agregasi untuk laporan. PostgreSQL 16 memenuhi semuanya.
12. **Di mana sistem dijalankan?**
    Railway, dengan empat layanan: Postgres, mosquitto (TCP Proxy publik), ingestion, dan dasbor. Ingestion terhubung ke broker lewat jaringan privat Railway.

### C. Validasi dan kualitas data

13. **Apa itu surat mati (*dead letter*)?**
    Tabel tempat menyimpan pesan yang ditolak, utuh beserta alasannya. Pesan tidak dibuang diam-diam, jadi bisa diaudit.
14. **Contoh pesan yang ditolak?**
    JSON rusak, `schema_version` bukan `1.0`, medan wajib hilang, `device_id` di JSON tidak sama dengan username MQTT atau topik, ukuran lebih dari 4096 byte.
15. **Apa beda ditolak dengan "di luar rentang" (`V8`)?**
    Ditolak berarti strukturnya salah, jadi masuk surat mati. Di luar rentang berarti strukturnya benar tetapi nilainya tidak wajar (mis. skor di luar 0–1). Pesan itu tetap disimpan dengan penanda, lalu dikecualikan dari statistik.
16. **Kenapa duplikatnya ribuan? Apa ada data hilang?**
    Tidak ada yang hilang. Duplikat adalah kiriman ulang QoS 1 saat koneksi tersendat. Basis data menolaknya dengan `ON CONFLICT DO NOTHING`, jadi baris telemetri tidak ganda.
17. **Apa arti *synthetic* dan mode *replay*/*live*?**
    `synthetic=true` adalah data uji buatan, disembunyikan secara bawaan di dasbor. *Replay* berarti ESP32 menjalankan model pada cuplikan dataset; *live* berarti membaca sensor nyata.

### D. OTA

18. **Apa itu OTA?**
    *Over-the-air*: memperbarui firmware lewat jaringan tanpa kabel USB.
19. **Apa itu partisi A/B, dan kenapa penting?**
    Flash punya dua slot program. Firmware baru ditulis ke slot yang tidak sedang berjalan, jadi program aktif tidak pernah ditimpa. Jika firmware baru gagal, perangkat kembali ke slot lama. Ini mencegah papan mati total (*brick*).
20. **Bagaimana memastikan firmware tidak rusak?**
    SHA-256 dihitung untuk tiap potongan dan untuk biner utuh. Jika tidak cocok, kampanye gagal dengan `hash_tidak_cocok`.
21. **Kenapa ada anti-downgrade?**
    Agar perangkat tidak bisa diturunkan ke versi lama yang mungkin punya celah. Perbandingan memakai `fw_version_code` (angka), bukan teks versi.
22. **Siapa saja yang bisa meluncurkan OTA?**
    Jawab jujur: dasbor dan API OTA saat ini belum memakai login. Pengamannya ada di lapisan lain. Hanya akun platform yang boleh menerbitkan `ota/offer` dan `ota/chunk` di broker. Biner dicek SHA-256, versi lebih rendah ditolak, dan firmware yang gagal uji mandiri otomatis dikembalikan. Penambahan login atau token adalah pengembangan berikutnya.
23. **Apakah koneksi MQTT terenkripsi?**
    Jawab jujur: broker publik Railway memakai TCP biasa tanpa TLS, sehingga sandi perangkat lewat jaringan tanpa enkripsi. Koneksi internal ingestion ke basis data memakai TLS. TLS untuk broker (port 8883) adalah pengembangan berikutnya.
24. **Apa yang dicek saat uji mandiri setelah boot?**
    Tiga hal: pembacaan perangkat keras wajar, inferensi vektor acuan sama dengan keluaran acuan, dan koneksi Wi-Fi/MQTT berhasil. Satu saja gagal → `ROLLED_BACK`.
25. **Apa yang diubah di versi `v6` dibanding sebelumnya?**
    Kendali aliran berbasis ACK: paling banyak 4 potongan boleh belum dikonfirmasi. Potongan tanpa ACK dikirim ulang dengan batas waktu adaptif. Hasil di `g00-b01`: 188,4 detik dibanding 274,4 detik pada `v5` (31% lebih cepat), 0 duplikat.
26. **Kenapa potongan 1024 byte?**
    Setelah Base64 dan JSON jadi sekitar 1,5 kB, masih aman di bawah batas 4096 byte, dan RAM ESP32 tidak terbebani.

### E. Laporan dan statistik

27. **Bagaimana angka di PDF tidak diketik manual?**
    Diambil otomatis dari basis data ke `stat.json`, lalu disuntikkan ke `nilai.tex`. Dijalankan dua kali, hash `stat.json` identik (`T-REP-02`).
28. **Kenapa `pdflatex` tanpa `-shell-escape`?**
    Agar teks dari perangkat (mis. label berisi `\write18` atau `\input`) tidak bisa menjalankan perintah di server saat PDF dibuat.
29. **Apa itu P95 latensi?**
    95% pesan sampai lebih cepat dari angka itu. Kami punya median 767,65 ms dan P95 1.268,46 ms (n = 1.257, uji lokal).
30. **Kenapa uji statistiknya nonparametrik?**
    Data latensi dan skor tidak berdistribusi normal, jadi dipakai Mann–Whitney U, Kruskal–Wallis, dan bootstrap. Bonferroni dipakai karena membandingkan banyak pasangan.

Pertanyaan lanjutan yang lebih teknis (IDLE menimpa status, alasan evolusi `v1`–`v6`, dan lainnya) ada di [panduan presentasi](panduan-presentasi.md) bagian 5.

---

## 3. Langkah Demo

### 3.1 Malam ini (H-1)

1. **Jangan push ke `main` sampai demo selesai.** Watch Paths Railway belum dipasang, jadi setiap push membangun ulang ketiga layanan, termasuk broker. Papan akan tersambung ulang di tengah persiapan.
2. Tanda tangani Pernyataan Integritas di `dok/laporan.pdf` (tiga anggota).
3. Siapkan sandi `g00-b01` di PowerShell untuk demo opsional di 3.4. Ambil dari `.env` lokal atau variabel Railway. Jangan ditampilkan di layar proyektor.
4. Pastikan `C:\Program Files\mosquitto\mosquitto_pub.exe` ada (sudah terpasang).
5. Isi daya laptop, siapkan kabel USB-C dan adaptor/powerbank untuk ESP32 `g00-b01`, serta hotspot cadangan.
6. Hubungi tim 5A: tanyakan apakah papan `g00-b02` dibawa dan dinyalakan saat demo. Demo inti tidak bergantung pada papan mereka.
7. Ambil ulang tangkapan layar `D1`–`D6` sebagai cadangan jika internet kampus bermasalah.

### 3.2 Pagi sebelum demo (30 menit sebelum giliran)

1. Nyalakan ESP32 `g00-b01` dan pastikan tersambung ke hotspot.
2. Jalankan cek kesehatan di PowerShell:

   ```powershell
   $BASE = "https://iot5c-platform-production.up.railway.app"
   Invoke-RestMethod "$BASE/healthz"
   (Invoke-RestMethod "$BASE/api/ota/registri").versi_server
   $rk = Invoke-RestMethod "$BASE/api/ringkasan"
   $rk.penghitung.total
   $rk.perangkat | Select-Object device_id, keadaan, alasan_state, fw_version, slot_aktif | Format-Table -AutoSize
   ```

   Hasil yang diharapkan: `ok`, `ota-ack-window-v6`, `ditolak` 0, dan `g00-b01` berstatus `online` di `1.3.0-rly` slot `B`.
3. Buka tab browser berikut secara berurutan:
   - Dasbor Railway.
   - Slide Canva *"Salinan dari PPT IOT"*.
   - `dok/laporan.pdf` dan `hasil/laporan_20261217.pdf`.
   - PowerShell dengan font besar (Ctrl + scroll).
4. Matikan notifikasi Windows (Focus Assist).

### 3.3 Jalannya demo inti (±8 menit)

| Menit | Pembicara | Yang dilakukan di layar | Yang diucapkan |
|---|---|---|---|
| 0–1 | Felix | Slide Overview | Pembagian 5A dan 5C, empat pilar platform |
| 1–2 | Felix | Slide 3B | Topik lima segmen, ACL per perangkat, validasi `V1`–`V8`, surat mati |
| 2–3 | Ma'ash | Slide 3C | 11 tabel, deduplikasi QoS 1, tiga keadaan perangkat |
| 3–5 | Ma'ash | Dasbor, tab **Armada & Inferensi** | Tunjukkan `g00-b01` daring dan `g00-b02` dengan versi firmware dan slot aktifnya; grafik inferensi; pilih filter perangkat |
| 5–6 | Ma'ash | Dasbor, tab **Penerimaan & Alarm** | Bacakan pesan diterima, 0 ditolak, 0 surat mati, duplikat terfilter, 0 alarm aktif |
| 6–7 | Ma'ash | Dasbor, tab **Kampanye OTA** | Riwayat `ota-000021` (rollback), `ota-000022` (naik ke 1.0.1), `ota-000023` (tolak turun versi), `ota-000018` (v6, 188,4 detik) |
| 7–8 | Bintang | `dok/laporan.pdf` dan laporan otomatis | Matriks 24/25, integrasi I3 dan I4 lulus, angka diambil otomatis, lalu sebutkan butir yang belum selesai |

### 3.4 Demo langsung opsional (pilih sesuai waktu)

Semua demo di bawah memakai papan milik sendiri (`g00-b01`), jadi tidak bergantung pada tim 5A. Siapkan variabel ini dulu di PowerShell (sandi diketik, jangan ditampilkan):

```powershell
$MQ = "C:\Program Files\mosquitto\mosquitto_pub.exe"
$H = "roundhouse.proxy.rlwy.net"; $P = 43571
$SANDI = Read-Host "Sandi g00-b01" -AsSecureString
$S = [Runtime.InteropServices.Marshal]::PtrToStringAuto([Runtime.InteropServices.Marshal]::SecureStringToBSTR($SANDI))
```

**Demo A — Broker menolak akses tanpa sandi yang benar (±30 detik, aman).**

```powershell
& $MQ -h $H -p $P -t "iot5/uji/g00-b01/telemetry/inference" -m "tes"
& $MQ -h $H -p $P -u g00-b01 -P salah -t "iot5/uji/g00-b01/telemetry/inference" -m "tes"
```

Hasil yang diharapkan: keduanya ditolak dengan pesan *not authorised*. Kalimat: "Broker tidak menerima akses anonim maupun sandi salah."

**Demo B — ACL: `g00-b01` tidak boleh menulis atas nama `g00-b02` (±30 detik, aman).**

```powershell
& $MQ -h $H -p $P -u g00-b01 -P $S -V mqttv5 -d -q 1 -t "iot5/uji/g00-b02/telemetry/inference" -m "{}"
```

Hasil yang diharapkan: baris `Received PUBACK` dengan kode alasan bukan 0 (135 = tidak diizinkan), dan tidak ada data baru untuk `g00-b02` di dasbor. Kalimat: "Satu perangkat tidak bisa memalsukan data perangkat lain."

**Demo C — Validasi: pesan rusak masuk surat mati (±1 menit).**

> Demo ini menambah angka **ditolak** dan **surat mati** di produksi dari 0 menjadi 1. Jalankan hanya jika tim setuju angka 0 itu berubah.

```powershell
& $MQ -h $H -p $P -u g00-b01 -P $S -q 1 -t "iot5/uji/g00-b01/telemetry/inference" -m "{rusak"
```

Klik **Muat Ulang Data** di tab Penerimaan & Alarm. Surat mati bertambah 1 dengan alasan JSON tidak sah. Kalimat: "Pesan salah tidak dibuang, tetapi disimpan utuh beserta alasannya."

**Demo D — LWT: cabut daya papan (±2 menit, aman).**

1. Cabut kabel daya ESP32 `g00-b01`.
2. Tunggu sekitar 30–40 detik, lalu klik **Muat Ulang Data** di tab Armada & Inferensi. Status berubah menjadi **hilang kontak** (`offline_hilang`, alasan `will`).
3. Colokkan kembali. Setelah papan tersambung (±20 detik), status kembali **daring** (alasan `boot`).

Kalimat: "Broker menerbitkan wasiat perangkat saat putus mendadak, jadi platform bisa membedakan mati terencana dan hilang kontak."

**Demo E — OTA anti-downgrade (±30 detik, aman, papan tidak berubah).**

1. Buka tab **Kampanye OTA**.
2. Di **Kirim Pembaruan OTA**, pilih versi **`1.2.3`** dari registri.
3. Perangkat sasaran: `g00-b01`. Biarkan **Izinkan turun versi** tidak dicentang.
4. Klik **Luncurkan Kampanye OTA**.

Hasil yang diharapkan: dalam beberapa detik kampanye baru berstatus **`FAILED`** dengan alasan `versi_turun` dan 0 potongan terkirim. Kalimat: "Papan menolak versi lebih lama, jadi tidak bisa diturunkan ke firmware yang rentan."

**Demo F — OTA rollback (±3–4 menit, papan kembali ke versi semula).**

1. Pastikan `g00-b01` daring dan sinyal hotspot bagus.
2. Di **Kirim Pembaruan OTA**, pilih versi **`1.4.0-rly-fail`**, sasaran `g00-b01`, lalu luncurkan.
3. Sambil menunggu, jelaskan alurnya: `OFFERED` → `DOWNLOADING` (1005 potongan, ±5,6 potongan/detik) → `VERIFYING` → `REBOOTING` → `SELF_TEST` gagal → **`ROLLED_BACK`**.
4. Setelah selesai, tunjukkan di tab Armada bahwa `g00-b01` tetap di `1.3.0-rly` slot `B`.

Kalimat: "Firmware ini sengaja dibuat gagal uji mandiri. Papan otomatis kembali ke firmware lama tanpa disentuh."

Jika status tertahan `OFFERED` lebih dari 60 detik, tekan tombol RST di ESP32. Jika tetap tertahan, hentikan demo F dan tunjukkan riwayat `ota-000018` sebagai gantinya.

> Jika tim 5A membawa `g00-b02` dalam keadaan daring di `1.0.1`, Demo E bisa diulang dengan versi `1.0.1` dan sasaran `g00-b02` (hasil `versi_turun` dalam ±3 detik, seperti `ota-000023`).

### 3.5 Rencana cadangan

| Masalah | Tindakan |
|---|---|
| Dasbor tidak terbuka (502 atau lambat) | Tunggu 30 detik dan cek `/healthz`. Jika tetap gagal, tunjukkan tangkapan layar `dok/tangkapan_dasbor/` dan log di `hasil/`. |
| Internet kampus memblokir port 43571 | Lewati demo A–C; demo D–F tetap bisa jika ESP32 memakai hotspot sendiri. |
| `g00-b01` tidak daring | Cek hotspot, tekan RST, lalu tunggu 30 detik. Jika tetap gagal, demo cukup memakai riwayat di dasbor. |
| OTA tertahan atau putus di tengah | Tunjukkan riwayat kampanye yang sudah lulus (`ota-000018`, `ota-000021`–`ota-000023`) dan log buktinya. |
| Pertanyaan yang tidak bisa dijawab | Jawab jujur: "Itu belum kami uji, catatan kami ada di bagian keterbatasan laporan." |

### 3.6 Setelah demo

1. Jika demo C dijalankan, catat waktunya agar angka 1 surat mati di laporan berikutnya bisa dijelaskan.
2. Simpan log atau tangkapan layar demo E/F di `hasil/` bila ingin dijadikan bukti tambahan.
3. Pasang Watch Paths Railway (lihat [DEPLOY_RAILWAY.md](../DEPLOY_RAILWAY.md)) sebelum push berikutnya.
