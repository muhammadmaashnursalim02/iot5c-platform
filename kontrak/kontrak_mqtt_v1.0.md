# Kontrak Topik dan Muatan MQTT v1.0

**Status:** Draf Implementasi Kelas 5C (menunggu kesepakatan dan pembekuan bersama pasangan Kelas 5A; nilai bertanda `[ISI]` diisi saat sesi koordinasi M2/integrasi).

**Rujukan:** Lampiran A *Dokumen Penugasan Kolaboratif Teknologi IoT Kelas 5A & 5C* serta skema deklaratif aktual `platform/skema/muatan_v1.0.json` dan konfigurasi hak akses `broker/acl.conf`.

---

## A.1 Pola Topik dan Ruang Nama

Seluruh pesan menggunakan pola topik lima segmen:

```text
iot5/{tenant}/{device_id}/{kategori}/{subtopik}
```

| Komponen | Bentuk & Aturan | Keterangan |
|---|---|---|
| `iot5` | Awalan tetap | Awalan tetap untuk seluruh proyek mata kuliah. |
| `{tenant}` | Alfanumerik / tanda hubung (`uji` sementara; `[ISI_DARI_DOSEN]` saat final) | Pengenal pasangan kelompok. Pengujian aktif pada broker daring Railway (`roundhouse.proxy.rlwy.net:43571`, dasbor `https://iot5c-platform-production.up.railway.app`) maupun uji lokal `.env` sementara memakai `uji` hingga ada penyesuaian resmi dari dosen. |
| `{device_id}` | `^[a-z0-9-]+$`, maks 64 karakter | Unik per papan fisik, tidak boleh dipakai ulang, serta wajib sama persis dengan `username` MQTT dan medan `device_id` di JSON. Alokasi uji aktif saat ini: `g00-b01` (papan ESP32-S3 Kelompok 7 / 5C), `g00-b02` dan `g00-b03` (papan 1 & 2 mitra Kelas 5A). |
| `{kategori}` | `telemetry`, `event`, `ota`, atau `state` | Tetap sesuai kategori; kategori lain ditolak. |
| `{subtopik}` | Subtopik baku pada Tabel A.2 | Menentukan aturan validasi skema dan tabel penyimpanan PostgreSQL. |

Layanan ingestion Kelas 5C berlangganan pola `iot5/{tenant}/+/+/+` dengan QoS 1 (`clean_session=false`, `keep_alive=30` detik).

---

## A.2 Daftar Topik Lengkap (Tabel A.2)

Seluruh kolom QoS, *retained*, dan arah terbit telah diselaraskan dengan Lampiran A Panduan Penugasan dan konfigurasi broker Mosquitto Kelas 5C:

| Topik Lengkap (`iot5/{tenant}/{device_id}/...`) | Penerbit | Pelanggan | QoS | Retained | Laju Maksimum |
|---|---|---|---|---|---|
| `telemetry/inference` | 5A | 5C | 1 | Tidak | `[ISI, usulan 1/detik]` |
| `telemetry/raw` | 5A | 5C | 0 | Tidak | `[ISI, usulan 10/detik]` |
| `telemetry/health` | 5A | 5C | 1 | Tidak | `[ISI, usulan 1/menit]` |
| `event/alarm` | 5A | 5C | 1 | Tidak | Dipicu kejadian, jeda min `[ISI]` |
| `ota/status` | 5A | 5C | 1 | Tidak | Dipicu transisi keadaan OTA |
| `ota/ack` | 5A | 5C | 1 | Tidak | Satu per potongan (atau batch `[ISI]`) |
| `ota/offer` | 5C | 5A | 1 | Tidak | Dipicu peluncuran kampanye OTA |
| `ota/chunk` | 5C | 5A | 1 | Tidak | `[ISI, usulan 20/detik]` (jeda default server 25 ms) |
| `state/online` | 5A | 5C | 1 | Ya | Saat sambung (`boot`/`reconnect`) & putus (`shutdown`/`will`) |

---

## A.3 Medan Muatan Bersama dan Muatan per Topik

Seluruh muatan wajib berbentuk **JSON UTF-8** dengan ukuran maksimum **4096 byte** (diselaraskan dari `ukuran_maks_byte` pada `platform/skema/muatan_v1.0.json`).

### 1. Medan Wajib Semua Muatan (Tabel A.3)

| Medan | Tipe JSON Schema | Keterangan |
|---|---|---|
| `schema_version` | `string` (enum: `["1.0"]`) | Versi kontrak muatan; nilai lain ditolak (`versi_tidak_dikenal`). |
| `device_id` | `string` (`^[a-z0-9-]+$`, 1..64) | Harus identik dengan segmen `{device_id}` pada topik (`id_tidak_cocok` bila berbeda). |
| `msg_id` | `string` (1..128 karakter) | Unik per perangkat (disarankan `{device_id}-{seq}`). Kunci deduplikasi DB `UNIQUE(device_id, msg_id)`. |
| `ts` | `string` (ISO 8601 UTC eksplisit) | Penanda waktu saat pesan dibuat, mis. `"2026-12-16T08:30:00Z"`. |
| `ts_sync` | `boolean` | `false` jika jam SNTP perangkat belum tersinkronisasi; platform memakai `waktu_terima` server dan mengecualikan baris dari metrik kelatenan ujung ke ujung. |
| `uptime_ms` | `integer` (`>= 0`) | Lama hidup perangkat sejak boot dalam milidetik. |
| `fw_version` | `string` (`minLength: 1`) | Versi firmware yang sedang berjalan di perangkat; menjadi sumber tunggal kebenaran kolom firmware pada dasbor (panel D2). |
| `mode` | `string` (enum: `["replay", "live"]`) | Penanda sumber cuplikan (`replay` untuk uji cuplikan berlabel, `live` untuk pembacaan sensor ADC nyata). |
| `synthetic` | `boolean` | `true` untuk pesan penerbit tiruan/uji beban; wajib dikecualikan (`synthetic=false`) dari statistik inferensi, regresi, dan kelatenan laporan resmi. |

### 2. Rincian Medan Tambahan per Topik

#### a. `telemetry/inference`
- **Medan wajib tambahan:** `model_id` (`string`, `minLength: 1`), `tugas` (`"klasifikasi"` atau `"regresi"`), `latensi_inferensi_us` (`integer`).
- **Medan klasifikasi:** `label` (`string | null`), `label_idx` (`integer`), `skor` (`number[] | null`), `model_sha256` (`string`), `sumber_cuplikan` (`string`).
- **Medan regresi:** `label: null`, `skor: null`, `nilai` (`number | object | null` tergantung kesepakatan M2; pada implementasi skema v1.0 saat ini medan `nilai` bertipe `number | null` dan `nilai_satuan` bertipe `string | null`, mis. `"ppm"` — penyesuaian jika memakai objek per gas dicatat saat pembekuan M2).

```json
{
  "schema_version": "1.0",
  "device_id": "g00-b01",
  "msg_id": "g00-b01-inf-000001",
  "ts": "2026-12-16T08:30:00Z",
  "ts_sync": true,
  "uptime_ms": 12500,
  "fw_version": "1.2.3",
  "mode": "replay",
  "synthetic": false,
  "model_id": "P2-v1",
  "model_sha256": "<sha256-ilustratif>",
  "tugas": "klasifikasi",
  "label": "etanol",
  "label_idx": 0,
  "skor": [0.91, 0.04, 0.02, 0.01, 0.01, 0.01],
  "nilai": null,
  "nilai_satuan": null,
  "latensi_inferensi_us": 420,
  "sumber_cuplikan": "D2:batch08:baris00000"
}
```
*(Seluruh nilai numerik di atas bersifat **ilustratif**.)*

#### b. `telemetry/raw`
- **Medan wajib tambahan:** `kanal` (`array`), `nilai_adc` (`array`), `nilai_satuan` (`string`, mis. `"LSB"`).
- **Medan opsional:** `resistansi_kohm` (`number[]`), `suhu_c` (`number | null`), `kelembapan_rh` (`number | null`), `catatan` (`string`).

#### c. `telemetry/health`
- **Medan wajib tambahan:** `heap_bebas_byte` (`integer`), `rssi_dbm` (`integer`), `reconnect_count` (`integer`), `publish_gagal_count` (`integer`), `reset_reason` (`string`), `slot_aktif` (`string`).

#### d. `event/alarm`
- **Medan wajib tambahan:** `jenis` (`string`, `minLength: 1`, daftar nilai baku `[ISI saat M2]`), `tingkat` (`"info" | "peringatan" | "kritis"`), `pesan` (`string`, wajib disanitasi sebelum dirender di dasbor dan LaTeX).
- **Medan opsional:** `nilai_pemicu` (`number`), `ambang` (`number`).

#### e. `state/online` (Retained & Last Will)
- **Medan wajib tambahan:** `status` (`"online" | "offline"`), `alasan` (`"boot" | "reconnect" | "shutdown" | "will"`), `slot_aktif` (`string`, `minLength: 1`).
- **Mekanisme 3 Keadaan Perangkat (Bagian 9):**
  1. `online`: terbit `status="online"`, `alasan="boot"` atau `"reconnect"`.
  2. `offline_pemberitahuan`: perangkat menerbitkan sendiri `status="offline"`, `alasan="shutdown"` sebelum memutus koneksi.
  3. `offline_hilang`: broker menerbitkan pesan wasiat (*Last Will and Testament*, LWT) ber-muatan `status="offline"`, `alasan="will"`, **atau** pengawas di layanan ingestion menandai `alasan="timeout"` bila perangkat tidak mengirim kabar melebihi `BATAS_HILANG_DETIK` (default `90` detik).

#### f. `ota/status` dan `ota/ack`
Rincian lengkap skema `ota/offer`, `ota/chunk`, `ota/status`, dan `ota/ack` didefinisikan pada dokumen pasangan [`kontrak_ota_v1.0.md`](kontrak_ota_v1.0.md).

---

## A.4 Aturan Validasi di Sisi Platform (V1–V8)

Semua aturan validasi dijalankan secara deklaratif oleh layanan `ingestion` (`platform/ingestion/src/valid.rs`) mengacu ke berkas `platform/skema/muatan_v1.0.json`:

| Kode | Kondisi Pemeriksaan | Perilaku Platform | Kode Alasan di `surat_mati` / Penanda |
|---|---|---|---|
| **V1** | Muatan bukan JSON UTF-8 yang sah | Ditolak ke tabel `surat_mati`; penghitung `ditolak` bertambah | `json_tidak_sah` |
| **V2** | `schema_version` tidak ada di `versi_dikenal` (`["1.0"]`) | Ditolak ke `surat_mati` | `versi_tidak_dikenal` |
| **V3** | Medan wajib global atau per-topik tidak ada | Ditolak ke `surat_mati` beserta nama medannya | `medan_hilang:<nama_medan>` |
| **V4** | Tipe data, pola regex, panjang, atau nilai `enum` tidak sesuai skema | Ditolak ke `surat_mati` beserta nama medannya | `tipe_salah:<nama_medan>` |
| **V5** | `device_id` di JSON berbeda dengan segmen `{device_id}` topik | Ditolak ke `surat_mati` | `id_tidak_cocok` |
| **V6** | Ukuran mentah muatan melebihi `ukuran_maks_byte` (`4096` byte) | Ditolak sebelum penguraian JSON penuh (anti-DoS) | `terlalu_besar` |
| **V7** | Pasangan `(device_id, msg_id)` sudah tercatat di tabel tujuan (`telemetri` / `kejadian`) | Dibuang idempoten (`ON CONFLICT DO NOTHING`); menaikkan penghitung `duplikat`, **bukan** `ditolak` | Penghitung `penghitung.duplikat` |
| **V8** | Nilai numerik berada di luar rentang wajar (`rentang_v8` di `muatan_v1.0.json`) | Tetap **disimpan** di `telemetri` dengan kolom `di_luar_rentang = true` agar jejak audit utuh tanpa mencemari statistik | `di_luar_rentang = true` |

**Batas `rentang_v8` pada `platform/skema/muatan_v1.0.json`:**
- Elemen `skor[]`: `[0.0, 1.0]`
- `latensi_inferensi_us`: `>= 0`
- `rssi_dbm`: `[-120.0, 0.0]`
- `kelembapan_rh`: `[0.0, 100.0]`
- `suhu_c`: `[-40.0, 125.0]`

---

## A.5 Kontrol Akses Broker (Mosquitto ACL)

Sesuai `broker/acl.conf` dan `broker/mosquitto.conf` (`allow_anonymous false`):
- **Pengguna perangkat (`%u` = `{device_id}`):**
  - `write`: `telemetry/#`, `event/#`, `ota/status`, `ota/ack` hanya di bawah `iot5/{tenant}/%u/...`
  - `readwrite`: `iot5/{tenant}/%u/state/online`
  - `read` saja: `iot5/{tenant}/%u/ota/offer` dan `iot5/{tenant}/%u/ota/chunk` (perangkat **tidak** memiliki hak terbit OTA maupun hak membaca/menulis topik perangkat lain)
- **Pengguna platform (`platform5c`):**
  - `read`: `iot5/{tenant}/#`
  - `write`: `iot5/{tenant}/+/ota/offer`, `iot5/{tenant}/+/ota/chunk`, `iot5/{tenant}/+/state/online`

---

## A.6 Riwayat Versi Kontrak

| Versi | Tanggal | Disetujui oleh | Perubahan |
|---|---|---|---|
| 1.0-draf | 2026-12-16 | `[5A]` (menunggu) / `5C` | Draf diselaraskan dengan Lampiran A Panduan, `platform/skema/muatan_v1.0.json`, dan `broker/acl.conf`. Siap dibekukan bersama 5A pada `[ISI tanggal]`. |
| 1.0-draf.1 | 2026-12-18 | `[5A]` (menunggu) / `5C` | Penyelarasan `{tenant}` sementara `uji`, endpoint broker Railway (`roundhouse.proxy.rlwy.net:43571`), dan alokasi `device_id` `g00-b02`/`g00-b03` sesuai [`panduan_integrasi_kelas_5a.md`](panduan_integrasi_kelas_5a.md). |
