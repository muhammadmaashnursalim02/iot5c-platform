# Panduan Deploy Platform Kelas 5C (`iot5c-platform`) ke Railway

Panduan ini menyiapkan **1 Project Railway** berisi **4 layanan** untuk sesi integrasi lintas kelas (`5A–5C`) menggunakan protokol **MQTT TCP biasa + autentikasi & ACL per perangkat**:

1. **PostgreSQL** *(Managed Database Railway)* — menyimpan skema & migrasi otomatis saat `ingestion`/`dasbor` mulai berjalan (`pg_advisory_lock(505105)`, nonaktifkan dengan `AUTO_MIGRATE=0` bila diperlukan).
2. **`mosquitto`** (`Dockerfile Path: broker/Dockerfile`) — broker Eclipse Mosquitto dengan `allow_anonymous false`, sandi ter-hash, ACL per `{device_id}`, dan **TCP Proxy** untuk ESP32 dari internet.
3. **`ingestion`** (`Dockerfile Path: platform/Dockerfile.ingestion`) — berlangganan `iot5/<TENANT>/+/+/+` lewat jaringan privat Railway dan menulis ke PostgreSQL (`tls-rustls` aktif).
4. **`dasbor`** (`Dockerfile Path: platform/Dockerfile.dasbor`) — antarmuka web panel `D1–D6`, server OTA MQTT, dan endpoint healthcheck `/healthz`.

---

## Langkah 1 — Buat Project & Database PostgreSQL di Railway

1. Masuk ke [Railway](https://railway.app), klik **New Project** → **Deploy from GitHub repo**, lalu pilih repositori **`muhammadmaashnursalim02/iot5c-platform`** (branch `main`).
2. Sebelum menambah service GitHub kedua, klik **+ Create** → **Database** → **Add PostgreSQL**.
3. Pastikan nama service database adalah **`Postgres`** (nama default Railway; jika berbeda, sesuaikan `${{NamaService.DATABASE_URL}}` pada langkah variabel di bawah).

---

## Langkah 2 — Tambahkan 3 Layanan Aplikasi dari Repo GitHub yang Sama

Dari canvas Project Railway, klik **+ Create** → **GitHub Repo** → pilih `iot5c-platform` sebanyak **3 kali** hingga ada 3 service terpisah, lalu buka tab **Settings** masing-masing:

| Nama Service (ubah agar rapi) | Build → Root Directory | Build → Dockerfile Path |
|---|---|---|
| **`mosquitto`** | `/` *(kosong / default)* | `broker/Dockerfile` |
| **`ingestion`** | `/` *(kosong / default)* | `platform/Dockerfile.ingestion` |
| **`dasbor`** | `/` *(kosong / default)* | `platform/Dockerfile.dasbor` |

*(Catatan: `.dockerignore` sudah mengecualikan berkas lokal seperti `.env`, `hasil/`, `dok/`, `platform/target/`, dan `secrets.h` sehingga build image bersih dan aman.)*

### Anjuran: Atur *Watch Paths* agar Push Dokumen Tidak Me-*restart* Broker

Tanpa *Watch Paths*, **setiap push ke `main` membangun ulang ketiga layanan**, termasuk `mosquitto`, walaupun yang berubah hanya dokumen. Saat broker di-*restart*, semua papan terputus lalu tersambung ulang. Ini sudah terjadi dua kali (20 Des 2026, sekitar 30 detik setelah push), dan akibatnya:
- kampanye OTA yang sedang berjalan bisa terputus di tengah jalan (`ota-000016` berhenti di `3/1005`);
- papan Kelas 5A `g00-b02` tidak merespons `ota/offer` lagi sampai tombol RST ditekan, karena firmware-nya belum berlangganan ulang topik OTA setelah *reconnect* (lihat [panduan integrasi 5A bagian 4A](kontrak/panduan_integrasi_kelas_5a.md)).

Buka **Settings → Build → Watch Paths** di tiap layanan, lalu isi sesuai berkas yang benar-benar dipakai Dockerfile-nya:

| Service | Watch Paths | Alasan |
|---|---|---|
| **`mosquitto`** | `/broker/**` | `broker/Dockerfile` hanya menyalin `broker/acl.conf` dan `broker/entrypoint.sh`. |
| **`ingestion`** | `/platform/**` | `platform/Dockerfile.ingestion` menyalin seluruh `platform/` (kode Rust & `skema/muatan_v1.0.json`). |
| **`dasbor`** | `/platform/**`<br>`/dasbor_web/**` | `platform/Dockerfile.dasbor` menyalin `platform/` dan aset web `dasbor_web/`. |

Bila `.dockerignore` diubah, tambahkan juga `/.dockerignore` sementara atau picu *redeploy* manual dari Railway.

Setelah diatur:
- Push yang hanya mengubah `dok/`, `kontrak/`, `README.md`, `STATUS-PROYEK.md`, `alat/`, atau `laporan_otomatis/` **tidak memicu build apa pun**, sehingga papan tetap tersambung.
- Perubahan peladen OTA (`platform/dasbor/`) hanya me-*redeploy* `dasbor` dan `ingestion`, dan broker tidak ikut restart. Namun kampanye OTA yang sedang berjalan tetap terhenti, karena pengirim potongan berjalan di dalam proses `dasbor`. Jangan push perubahan `platform/` atau `dasbor_web/` saat kampanye OTA sedang berlangsung.
- Perubahan `broker/` tetap me-*restart* broker. Jadwalkan push semacam itu di luar sesi integrasi bersama Kelas 5A dan beri tahu mereka lebih dulu.

Untuk memeriksa hasilnya, push perubahan kecil di `dok/` lalu pastikan tab **Deployments** ketiga layanan tidak memulai build baru dan Panel D1 tidak menampilkan `alasan: reconnect` baru.

---

## Langkah 3 — Isi Environment Variables Tiap Layanan

Gunakan nilai **Tenant** dan **daftar perangkat** yang sudah disepakati bersama pasangan Kelas 5A (contoh berikut memakai `TENANT=uji`; ubah saat kontrak dibekukan):

### A. Service `mosquitto` → tab **Variables**
```ini
MQTT_BIND=0.0.0.0
MQTT_PORT=1884
TENANT=uji
MQTT_USER=platform5c
MQTT_PASS=GANTI_SANDI_PLATFORM_KUAT
MQTT_DEVICES=g00-b01:GANTI_SANDI_1,g00-b02:GANTI_SANDI_2,g00-b03:GANTI_SANDI_3
```
> **Penting untuk ACL (`broker/acl.conf`):** setiap pasangan `id:sandi` pada `MQTT_DEVICES` **harus** sama antara `username` MQTT dan segmen `{device_id}` pada topik (`pattern write iot5/__TENANT__/%u/...`). Pisahkan antarperangkat dengan koma tanpa spasi tambahan atau gunakan sandi acak yang dibagikan privat ke tim Kelas 5A.

### B. Service `ingestion` → tab **Variables**
```ini
DATABASE_URL=${{Postgres.DATABASE_URL}}
MQTT_HOST=${{mosquitto.RAILWAY_PRIVATE_DOMAIN}}
MQTT_PORT=1884
MQTT_USER=platform5c
MQTT_PASS=${{mosquitto.MQTT_PASS}}
TENANT=${{mosquitto.TENANT}}
BATAS_HILANG_DETIK=90
```

### C. Service `dasbor` → tab **Variables**
```ini
DATABASE_URL=${{Postgres.DATABASE_URL}}
MQTT_HOST=${{mosquitto.RAILWAY_PRIVATE_DOMAIN}}
MQTT_PORT=1884
MQTT_USER=platform5c
MQTT_PASS=${{mosquitto.MQTT_PASS}}
TENANT=${{mosquitto.TENANT}}
ALARM_AKTIF_MENIT=30
```
*(Jangan isi `DASBOR_PORT` agar biner `dasbor` otomatis mengikuti variabel `PORT` dari Railway, atau samakan Target Port domain dengan `3000`.)*

---

## Langkah 4 — Aktifkan Jaringan Publik (TCP Proxy & Domain Web) & Volume

1. **Publikasikan Broker MQTT untuk ESP32 (`mosquitto`):**
   - Buka service **`mosquitto`** → **Settings** → **Networking** → **TCP Proxy**.
   - Masukkan port container **`1884`** lalu buat proxy.
   - Railway akan memberi alamat TCP publik seperti:
     `monorail.proxy.rlwy.net:12345` *(contoh; catat host dan port acak dari Railway Anda)*.
2. **Publikasikan Dasbor Web (`dasbor`):**
   - Buka service **`dasbor`** → **Settings** → **Networking** → **Generate Domain** (pilih target port `3000` bila diminta).
   - Pada **Settings** → **Deploy** → **Healthcheck Path**, isi **`/healthz`**.
3. **Pasang Persistent Volume *(Sangat Disarankan)*:**
   - Pada service **`dasbor`**: mount Volume ke **`/app/ota_bin`** supaya file `.bin` firmware yang diunggah lewat Panel `D4` tidak hilang saat container *redeploy*.
   - Pada service **`mosquitto`** *(opsional)*: mount Volume ke **`/mosquitto/data`** bila ingin sesi QoS 1 / pesan *retained* bertahan saat broker *restart*.

Klik **Deploy** pada seluruh service, lalu pastikan log `mosquitto` mencetak:
`Mosquitto siap: listener=0.0.0.0:1884, tenant=..., platform_user=platform5c`
dan log `ingestion` mencetak:
`ingestion: langganan iot5/<TENANT>/+/+/+ (batas_hilang=90d)`.

---

## Langkah 5 — Uji Koneksi ESP32-S3 & Integrasi Kelas 5A

1. **Uji halaman web dasbor:** buka `https://<domain-dasbor-anda>.up.railway.app/healthz` (harus tampil `ok`), lalu buka URL utama `/` untuk menampilkan panel `D1–D6`.
2. **Uji ESP32-S3 (`g00-b01`) ke Railway:**
   Pada `alat/firmware_uji_5c/secrets.h` (lokal, diabaikan Git):
   ```cpp
   #define WIFI_SSID "SSID_WIFI_INTERNET"
   #define WIFI_PASS "SANDI_WIFI"
   #define MQTT_HOST "monorail.proxy.rlwy.net" // host TCP Proxy Railway
   #define MQTT_PORT 12345                     // port TCP Proxy Railway
   #define TENANT "uji"                        // samakan dengan TENANT Railway
   #define DEVICE_ID "g00-b01"
   #define DEVICE_PASS "GANTI_SANDI_1"
   ```
   Setelah di-*flash*, pantau Panel `D1` & `D3` di URL dasbor Railway sampai status `g00-b01` menjadi `online`.
3. **Kredensial yang diberikan ke tim Kelas 5A *(via jalur privat)*:**
   - **Broker TCP:** `<host>.proxy.rlwy.net` dan port `<port_tcp_publik>`
   - **Tenant:** `<TENANT>`
   - **Akun per papan:** pasangan `device_id` (username) & `password` yang telah didaftarkan pada `MQTT_DEVICES`
   - **URL Dasbor pemantauan bersama:** `https://<domain-dasbor-anda>.up.railway.app`

---

## Langkah 6 — Pembangkitan Laporan PDF dari Laptop Lokal (`laporan_otomatis/jalankan.sh`)

Karena `gnuplot` dan MiKTeX (`pdflatex`) sudah terpasang di laptop Anda, laporan resmi tidak perlu di-*host* di Railway:

1. Di Railway, buka service **`Postgres`** → **Variables** → salin **`DATABASE_PUBLIC_URL`**.
2. Uji/jalankan pembangkitan laporan dari PowerShell dengan mengarahkan `DATABASE_URL` sementara ke Postgres publik Railway *(tanpa memodifikasi permanen `.env` atau menyimpannya ke Git)*:
   ```powershell
   $env:DATABASE_URL = "postgresql://postgres:...@...rlwy.net:.../railway?sslmode=require"
   & 'C:\Program Files\Git\bin\bash.exe' laporan_otomatis/jalankan.sh 2026-12-18 2026-12-18
   Remove-Item Env:DATABASE_URL
   ```
   *(Sesuaikan rentang tanggal `<YYYY-MM-DD_awal> <YYYY-MM-DD_akhir>` dengan tanggal sesi integrasi Anda.)*
