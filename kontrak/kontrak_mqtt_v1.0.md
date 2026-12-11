# Kontrak MQTT v1.0 (DRAF, belum dibekukan; beku di M2)

Sumber: Lampiran A Panduan Penugasan IoT 5A & 5C. Status: `[ISI]` = belum disepakati dengan 5A.

## Pola topik
`iot5/{tenant}/{device_id}/{kategori}/{subtopik}`
- `{tenant}`: `[ISI]` ditetapkan dosen pada M1.
- `{device_id}`: huruf kecil, angka, tanda hubung; unik per papan; tak dipakai ulang (mis. `g01-b01`).

## Topik
| Subtopik | Terbit | QoS | Retained | Laju maks |
|---|---|---|---|---|
| telemetry/inference | 5A | 1 | tidak | `[ISI]` mis. 1/detik |
| telemetry/raw | 5A | 0 | tidak | `[ISI]` mis. 10/detik |
| telemetry/health | 5A | 0 | tidak | `[ISI]` mis. 1/menit |
| event/alarm | 5A | 1 | tidak | dipicu kejadian |
| ota/status | 5A | 1 | tidak | `[ISI]` |
| ota/ack | 5A | 1 | tidak | satu per potongan |
| ota/offer | 5C | 1 | tidak | dipicu kampanye |
| ota/chunk | 5C | 1 | tidak | `[ISI]` mis. 20/detik |
| state/online | 5A | 1 | ya | saat sambung/putus |

`[PERLU VERIFIKASI]` QoS/laju kolom tabel A.2 PDF rusak saat ekstraksi; cocokkan dengan PDF asli.

## Medan wajib semua muatan
`schema_version`(string) `device_id`(string, sama dgn topik) `msg_id`(string, unik per perangkat, kunci dedup)
`ts`(ISO 8601 UTC, zona eksplisit) `ts_sync`(bool; false -> platform pakai waktu terima)
`uptime_ms`(int) `fw_version`(string) `mode`("replay"|"live") `synthetic`(bool; true dikecualikan dari statistik laporan).

## Medan tambahan
- inference: model_id, model_sha256, tugas, label, label_idx, skor[], nilai, nilai_satuan, latensi_inferensi_us, sumber_cuplikan
- raw: kanal[], nilai_adc[], nilai_satuan, resistansi_kohm[], suhu_c, kelembapan_rh
- health: heap_bebas_byte, rssi_dbm, reconnect_count, publish_gagal_count, reset_reason, slot_aktif
- alarm: jenis `[ISI]`, tingkat(info|peringatan|kritis), nilai_pemicu, ambang, pesan (dibersihkan sebelum tampil)
- state/online: status(online|offline), alasan(boot|will|shutdown), slot_aktif. Will message: status=offline, alasan=will.

## Validasi platform
V1 json_tidak_sah; V2 versi_tidak_dikenal; V3 medan_hilang (+nama medan); V4 tipe_salah; V5 id_tidak_cocok;
V6 terlalu_besar (maks 4096 byte `[ISI]`); V7 duplikat (device_id,msg_id) dibuang, dihitung duplikat bukan tolak;
V8 di_luar_rentang disimpan + ditandai.

## Riwayat
| Versi | Tanggal | Disetujui | Perubahan |
|---|---|---|---|
| 1.0 | [ISI] | [5A]/[5C] | Draf awal |
