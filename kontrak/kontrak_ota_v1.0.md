# Kontrak Manifes dan Protokol OTA v1.0

**Status:** Draf Implementasi Kelas 5C (menunggu kesepakatan dan pembekuan bersama pasangan Kelas 5A; nilai bertanda `[ISI]` disepakati saat sesi koordinasi M2/integrasi).

**Rujukan:** Lampiran B *Dokumen Penugasan Kolaboratif Teknologi IoT Kelas 5A & 5C*, `platform/dasbor/src/main.rs`, `platform/skema/muatan_v1.0.json`, `platform/basisdata/skema.sql`, dan `broker/acl.conf`.

---

## B.1 Manifes OTA (`ota/offer`)

Manifes kampanye diterbitkan oleh server OTA Kelas 5C ke topik `iot5/{tenant}/{device_id}/ota/offer` (QoS 1, tidak retained). Ketika biner diunggah ke `/api/ota/unggah`, server otomatis menghitung hash SHA-256 biner penuh, ukuran byte, serta `fw_version_code` semver (`major * 10000 + minor * 100 + patch` bila tidak diberikan eksplisit), lalu saat kampanye diluncurkan melalui `/api/ota/kampanye`, server menghasilkan pengenal unik `campaign_id` berpola `ota-NNNNNN` (mis. `ota-000015`).

### Contoh Muatan `ota/offer` (Ilustratif)

```json
{
  "schema_version": "1.0",
  "campaign_id": "ota-000015",
  "device_id": "g00-b01",
  "ts": "2026-12-16T07:32:46Z",

  "fw_version": "1.3.0-uji",
  "fw_version_code": 10300,
  "fw_sha256": "<isi_sha256_biner_firmware_64_hex>",
  "fw_size_byte": 3220,

  "chunk_size_byte": 1024,
  "chunk_count": 4,
  "chunk_encoding": "base64",

  "min_fw_version_code": 0,
  "allow_downgrade": false,

  "timeout_unduh_s": 300,
  "timeout_self_test_s": 120,

  "catatan": "Uji E2E OTA MQTT"
}
```
*(Seluruh nilai di atas bersifat **ilustratif**. Pengaturan bawaan server pada `platform/dasbor/src/main.rs`: `chunk_size_byte=1024` [rentang diizinkan `128..4096`], `allow_downgrade=false`, `min_fw_version_code=0`, `timeout_unduh_s=300` [`30..3600`], `timeout_self_test_s=120` [`10..1800`].)*

### Tabel B.1 — Pemeriksaan Wajib Manifes di Sisi Perangkat (5A)

| Medan Manifes | Pemeriksaan Wajib oleh Firmware Perangkat | Perilaku Jika Gagal (`ota/status`) |
|---|---|---|
| `campaign_id` | Disimpan dan diulang pada setiap `ota/status` dan `ota/ack` untuk memisahkan kampanye yang bertumpang tindih | `FAILED`, alasan `manifes_tidak_sah` |
| `fw_version_code` | Wajib lebih besar dari `fw_version_code` yang sedang berjalan, kecuali `allow_downgrade == true` | `FAILED`, alasan `versi_turun` (diuji di `T-OTA-06`) |
| `min_fw_version_code` | `fw_version_code` yang sedang berjalan tidak boleh lebih rendah dari batas ini (menjaga kompatibilitas rantai pembaruan) | `FAILED`, alasan `manifes_tidak_sah` |
| `fw_size_byte` | Harus muat pada kapasitas partisi OTA pasif di `partisi.csv` tanpa menghapus slot pasif sebelum lolos cek | `FAILED`, alasan `ukuran_melebihi_slot` |
| `chunk_count` | Jumlah potongan diterima sebelum tenggat `timeout_unduh_s` harus tepat sama (`0 .. chunk_count - 1`) | `FAILED`, alasan `unduh_tidak_lengkap` (diuji di `T-OTA-03`) |
| `fw_sha256` | Dicocokkan atas seluruh isi biner di partisi pasif setelah pengunduhan selesai dan sebelum partisi ditandai dapat di-boot | `FAILED`, alasan `hash_tidak_cocok` (diuji di `T-OTA-02`) |
| `timeout_unduh_s` | Pewaktu dimulai saat memasuki keadaan `DOWNLOADING` | `FAILED`, alasan `unduh_tidak_lengkap` |
| `timeout_self_test_s` | Pewaktu dimulai saat memasuki keadaan `SELF_TEST` setelah reboot ke slot sasaran | `ROLLED_BACK`, alasan `self_test_timeout` |

---

## B.2 Muatan Potongan (`ota/chunk`) dan Penulisan Idempoten

Setelah jeda inisialisasi singkat (`120 ms` sesudah `ota/offer`), server memotong biner menjadi blok sepanjang `chunk_size_byte` dan menerbitkan tiap blok ke `iot5/{tenant}/{device_id}/ota/chunk` (QoS 1, tidak retained) dengan jeda antarpotongan default `25 ms` (rentang `5..500 ms`).

**Flow control berbasis ACK (peladen `ota-ack-window-v6`).** Peladen tidak menerbitkan seluruh potongan sekaligus. Untuk tiap perangkat, paling banyak `jendela_ack` potongan (default `4`, rentang `1..16`; `0` = mode lama tanpa jendela) boleh terkirim tanpa `ota/ack`. Potongan berikutnya baru diterbitkan setelah ACK masuk, sehingga antrean MQTT/TCP pada papan tidak pernah lebih dari `jendela_ack` potongan. Potongan yang tidak terkonfirmasi dalam batas waktu adaptif (`1,2..12 s`, dihitung dari waktu bolak-balik ACK yang terukur) atau yang dibalas `chunk_hash_cocok=false` dikirim ulang, dan jendela diperkecil sementara (minimal `1`). Pengiriman ke perangkat dihentikan bila tidak ada ACK baru selama `90 s`; perangkat kemudian berakhir `FAILED` melalui `timeout_unduh_s`. Konsekuensi bagi firmware: **satu `ota/ack` per potongan wajib dikirim** (termasuk untuk potongan duplikat), dan potongan dapat tiba tidak berurutan sehingga penulisan harus memakai offset `seq × chunk_size_byte` (mis. `esp_ota_write_with_offset`).

### Contoh Muatan `ota/chunk` (Ilustratif)

```json
{
  "schema_version": "1.0",
  "campaign_id": "ota-000015",
  "device_id": "g00-b01",
  "seq": 0,
  "total": 4,
  "data": "<potongan_biner_tersandi_base64>",
  "chunk_sha256": "<sha256_potongan_mentah_sebelum_base64>"
}
```

**Aturan Penulisan Idempoten (Wajib untuk `T-OTA-07`):**
1. Karena MQTT QoS 1 menjamin *at-least-once delivery*, potongan yang sama (`seq`) dapat tiba lebih dari satu kali atau tidak berurutan.
2. Perangkat **wajib** mendekode `data` dari Base64, memverifikasi integritasnya terhadap `chunk_sha256`, lalu menulis tepat ke alamat offset partisi pasif sebesar `seq * chunk_size_byte` — **bukan** menambah (*append*) ke posisi penulisan berurutan.
3. Dengan penulisan berbasis offset, kedatangan ganda hanya menimpa lokasi byte yang identik dan hasil hash total (`fw_sha256`) tetap valid.

---

## B.3 Muatan `ota/status` dan `ota/ack`

Perangkat menerbitkan perubahan keadaan OTA ke `iot5/{tenant}/{device_id}/ota/status` (QoS 1) serta konfirmasi per potongan ke `iot5/{tenant}/{device_id}/ota/ack` (QoS 1). Layanan `ingestion` menyimpan status terkini ke `ota_perangkat` (menjadi panel **D4** dasbor beserta deteksi perangkat mandek) dan mencatat setiap transisi ke `riwayat_ota_status` untuk rekonstruksi linimasa laporan otomatis (`Gambar 8` & `Tabel 5`).

### Contoh Muatan `ota/status` (Ilustratif)

```json
{
  "schema_version": "1.0",
  "device_id": "g00-b01",
  "msg_id": "g00-b01-ota-000000001",
  "ts": "2026-12-16T07:32:47Z",
  "ts_sync": true,
  "uptime_ms": 14500,
  "fw_version": "1.2.3",
  "mode": "live",
  "synthetic": false,

  "campaign_id": "ota-000015",
  "state": "DOWNLOADING",
  "state_sebelumnya": "OFFERED",
  "alasan": null,
  "chunk_diterima": 1,
  "chunk_total": 4,
  "fw_version_berjalan": "1.2.3",
  "fw_version_sasaran": "1.3.0-uji",
  "slot_aktif": "A",
  "slot_sasaran": "B"
}
```

### Muatan `ota/ack` (Ilustratif)

```json
{
  "schema_version": "1.0",
  "device_id": "g00-b01",
  "msg_id": "g00-b01-ack-000000000",
  "ts": "2026-12-16T07:32:47Z",
  "ts_sync": true,
  "uptime_ms": 14510,
  "fw_version": "1.2.3",
  "mode": "live",
  "synthetic": false,

  "campaign_id": "ota-000015",
  "seq": 0,
  "diterima": true,
  "chunk_hash_cocok": true
}
```
Setiap konfirmasi disimpan idempoten di tabel `ota_potongan_ack(kampanye_id, device_id, seq)`. Kebijakan saat ini: satu `ota/ack` diterbitkan per satu potongan (bila laju konfirmasi membebani jaringan di lapangan, mekanisme batching dicatat di bagian Riwayat Versi sebelum pembekuan).

### Tabel B.2 — Daftar `state` dan `alasan` yang Diizinkan (`muatan_v1.0.json`)

Skema `platform/skema/muatan_v1.0.json` memvalidasi tepat **10 nilai `state`** dan **12 nilai `alasan` (+ `null`)** berikut (pesan dengan nilai lain ditolak ke `surat_mati` dengan `tipe_salah:state` atau `tipe_salah:alasan`):

| `state` | Kapan Diterbitkan | Nilai `alasan` yang Sah |
|---|---|---|
| `IDLE` | Saat boot normal atau setelah kampanye selesai | `null`, `kampanye_selesai`, `kampanye_dibatalkan` |
| `OFFERED` | Manifes `ota/offer` diterima dan sedang diperiksa | `null` |
| `DOWNLOADING` | Pemeriksaan awal manifes lulus; mengunduh potongan | `null` |
| `VERIFYING` | Seluruh potongan diterima; memverifikasi `fw_sha256` penuh | `null` |
| `READY_TO_BOOT` | Hash biner penuh cocok; partisi pasif ditandai *bootable* | `null` |
| `REBOOTING` | Tepat sebelum perangkat melakukan *software reset* | `null` |
| `SELF_TEST` | Setelah boot pertama dari slot baru; menjalankan uji mandiri | `null` |
| `CONFIRMED` | Seluruh pemeriksaan `SELF_TEST` lulus; slot baru dikunci permanen | `null` |
| `FAILED` | Kegagalan sebelum boot (slot aktif lama tetap utuh) | `manifes_tidak_sah`, `versi_turun`, `ukuran_melebihi_slot`, `unduh_tidak_lengkap`, `hash_tidak_cocok`, `tulis_flash_gagal` |
| `ROLLED_BACK` | Kegagalan setelah boot atau pemulihan slot lama selesai | `null`, `rollback_selesai`, `self_test_gagal`, `self_test_timeout`, `boot_gagal_watchdog` |

Catatan implementasi backend 5C: apabila terjadi konflik atau keterlambatan urutan pesan dari perangkat (mis. transisi ke `CONFIRMED` lalu ada pesan lama), tabel `kampanye_ota` dan `ota_perangkat` tetap mempertahankan catatan seluruh kampanye gagal (`FAILED` / `ROLLED_BACK`) untuk diekspor ke `hasil/registri_firmware.csv`.

---

## B.4 Uji Mandiri Setelah Boot (`SELF_TEST`)

Firmware sasaran **wajib** lulus tiga pemeriksaan minimum sebelum boleh mengirim `CONFIRMED` (jika salah satu gagal, perangkat menerbitkan `ROLLED_BACK` dengan alasan `self_test_gagal` dan memulihkan slot lama):
1. **Pembacaan perangkat keras:** minimal satu pembacaan pengubah analog ke digital (ADC) berhasil dan berada dalam rentang wajar.
2. **Kebenaran inferensi:** satu vektor acuan yang ditanam di dalam firmware dieksekusi dan keluarannya identik (dalam ambang toleransi yang ditetapkan 5A) terhadap keluaran acuan tertanam.
3. **Konektivitas jaringan:** sambungan Wi-Fi dan broker MQTT terbentuk, serta satu pesan status/telemetri berhasil diterbitkan ke platform (agar kegagalan tetap terlapor sebelum batas waktu *rollback* `timeout_self_test_s` / *watchdog*).

---

## B.5 Tata Letak Partisi A/B dan Keamanan Broker

1. **Tata letak slot ganda (`ota_0` / `ota_1`):**
   - Slot aktif yang sedang berjalan **tidak pernah ditimpa** selama proses OTA.
   - Potongan selalu ditulis ke slot pasif (mis. `slot_aktif = A`, `slot_sasaran = B`).
   - Setelah `CONFIRMED`, `otadata` mengunci slot B sebagai slot permanen; pada kampanye berikutnya peran A dan B bertukar.
2. **Hak Akses MQTT (`broker/acl.conf`):**
   - Perangkat hanya memiliki izin `read` pada `iot5/{tenant}/%u/ota/offer` dan `iot5/{tenant}/%u/ota/chunk`; perangkat **tidak** berhak menerbitkan pesan ke topik tersebut.
   - Hanya pengguna platform (`platform5c`) yang berhak menerbitkan ke `iot5/{tenant}/+/ota/offer` dan `iot5/{tenant}/+/ota/chunk`.

---

## B.6 Riwayat Versi Kontrak OTA

| Versi | Tanggal | Disetujui oleh | Perubahan |
|---|---|---|---|
| 1.0-draf | 2026-12-16 | `[5A]` (menunggu) / `5C` | Draf diselaraskan dengan Lampiran B Panduan, `platform/dasbor/src/main.rs`, `platform/skema/muatan_v1.0.json`, dan migrasi `004_kontrak_ota_dan_riwayat.sql`. Siap dibekukan bersama 5A pada `[ISI tanggal]`. |
| 1.0-draf (rev. 1) | 2026-12-20 | `5C` (menunggu tinjauan `[5A]`) | Peladen menambahkan flow control berbasis ACK (`jendela_ack`, default `4`) pada pengiriman `ota/chunk` (B.2). Format muatan tidak berubah; mode lama tetap tersedia dengan `jendela_ack: 0`. |
