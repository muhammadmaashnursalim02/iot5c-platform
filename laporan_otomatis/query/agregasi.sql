-- Kueri acuan agregasi laporan otomatis Kelas 5C.
-- Parameter periode: :awal (timestamptz inklusif), :akhir (timestamptz eksklusif + 1 hari).
-- Seluruh kueri telemetri dan kejadian menyaring synthetic = false dan di_luar_rentang = false untuk statistik akhir.

-- 1. Kesehatan penerimaan per perangkat (dari tabel penghitung)
SELECT
  device_id,
  COALESCE(SUM(diterima), 0) AS diterima,
  COALESCE(SUM(ditolak), 0) AS ditolak,
  COALESCE(SUM(duplikat), 0) AS duplikat
FROM penghitung
WHERE jam >= :awal::date::timestamptz
  AND jam < (:akhir::date + INTERVAL '1 day')::timestamptz
GROUP BY device_id
ORDER BY device_id;

-- 1b. Kesehatan penerimaan per jam (deret waktu Tabel 12.1)
SELECT
  to_char(jam AT TIME ZONE 'UTC', 'YYYY-MM-DD"T"HH24:MI"Z"') AS jam_utc,
  COALESCE(SUM(diterima), 0) AS diterima,
  COALESCE(SUM(ditolak), 0) AS ditolak,
  COALESCE(SUM(duplikat), 0) AS duplikat
FROM penghitung
WHERE jam >= :awal::date::timestamptz
  AND jam < (:akhir::date + INTERVAL '1 day')::timestamptz
GROUP BY jam
ORDER BY jam ASC;

-- 1c. Ekspor penghitung per perangkat per jam (hasil/penghitung_penerimaan.csv)
SELECT
  device_id,
  to_char(jam AT TIME ZONE 'UTC', 'YYYY-MM-DD"T"HH24:MI:SS"Z"') AS jam_utc,
  diterima,
  ditolak,
  duplikat
FROM penghitung
WHERE jam >= :awal::date::timestamptz
  AND jam < (:akhir::date + INTERVAL '1 day')::timestamptz
ORDER BY jam ASC, device_id ASC;

-- 2. Rincian alasan penolakan (dari tabel surat_mati)
SELECT
  alasan,
  COUNT(*) AS jumlah
FROM surat_mati
WHERE waktu_terima >= :awal::date::timestamptz
  AND waktu_terima < (:akhir::date + INTERVAL '1 day')::timestamptz
GROUP BY alasan
ORDER BY jumlah DESC, alasan ASC;

-- 3. Ketersediaan dan status armada perangkat
SELECT
  device_id,
  COALESCE(keadaan, 'tidak_diketahui') AS keadaan,
  COALESCE(fw_version, '-') AS fw_version,
  COALESCE(alasan_state, '-') AS alasan_state,
  GREATEST(0, EXTRACT(EPOCH FROM ((:akhir::date + INTERVAL '1 day')::timestamptz - state_diperbarui))::bigint) AS durasi_state_s
FROM perangkat
ORDER BY device_id;

-- 3b. Riwayat transisi keadaan perangkat untuk hitung proporsi daring & episode luring
SELECT
  device_id,
  EXTRACT(EPOCH FROM waktu)::double precision AS waktu_epoch_s,
  keadaan,
  COALESCE(alasan, '-') AS alasan
FROM riwayat_state_perangkat
WHERE waktu < (:akhir::date + INTERVAL '1 day')::timestamptz
ORDER BY device_id ASC, waktu ASC, id ASC;

-- 4. Kelatenan ujung ke ujung (non-sintetis, dalam rentang, ts_sync = true)
SELECT
  id,
  device_id,
  topik,
  GREATEST(0.0, EXTRACT(EPOCH FROM (waktu_terima - ts)) * 1000.0) AS latensi_ms
FROM telemetri
WHERE synthetic = false
  AND di_luar_rentang = false
  AND ts_sync = true
  AND ts IS NOT NULL
  AND waktu_terima >= :awal::date::timestamptz
  AND waktu_terima < (:akhir::date + INTERVAL '1 day')::timestamptz
ORDER BY latensi_ms ASC, id ASC;

-- 5. Sebaran label inferensi (non-sintetis, dalam rentang)
SELECT
  device_id,
  COALESCE(fw_version, '-') AS fw_version,
  COALESCE(muatan->>'label', 'tanpa_label') AS label,
  COUNT(*) AS jumlah
FROM telemetri
WHERE topik = 'telemetry/inference'
  AND synthetic = false
  AND di_luar_rentang = false
  AND waktu_terima >= :awal::date::timestamptz
  AND waktu_terima < (:akhir::date + INTERVAL '1 day')::timestamptz
GROUP BY device_id, fw_version, label
ORDER BY device_id, fw_version, label;

-- 5b. Sampel inferensi individual untuk ringkasan regresi & uji hipotesis antarperangkat
SELECT
  id,
  device_id,
  COALESCE(fw_version, '-') AS fw_version,
  COALESCE(muatan->>'tugas', '-') AS tugas,
  COALESCE(muatan->>'label', 'tanpa_label') AS label,
  CASE
    WHEN jsonb_typeof(muatan->'nilai') = 'number' THEN (muatan->>'nilai')::double precision
    WHEN jsonb_typeof(muatan->'skor') = 'array' THEN COALESCE(
      (SELECT MAX(val::double precision)
       FROM jsonb_array_elements_text(muatan->'skor') AS val
       WHERE val ~ '^-?[0-9]+(\.[0-9]+)?([eE][+-]?[0-9]+)?$'),
      0.0
    )
    ELSE 0.0
  END AS nilai_utama,
  COALESCE(muatan->>'latensi_inferensi_us', '0') AS latensi_inferensi_us
FROM telemetri
WHERE topik = 'telemetry/inference'
  AND synthetic = false
  AND di_luar_rentang = false
  AND waktu_terima >= :awal::date::timestamptz
  AND waktu_terima < (:akhir::date + INTERVAL '1 day')::timestamptz
ORDER BY waktu_terima ASC, id ASC;

-- 6. Ringkasan kampanye OTA
SELECT
  k.id,
  k.versi,
  k.jumlah_potongan,
  COALESCE(o.device_id, '-') AS device_id,
  COALESCE(o.keadaan, '-') AS keadaan,
  COALESCE(o.potongan_diterima, 0) AS potongan_diterima,
  COALESCE(o.alasan_gagal, '-') AS alasan_gagal,
  ROUND(GREATEST(0.0, EXTRACT(EPOCH FROM (COALESCE(o.diperbarui, k.dibuat) - k.dibuat)))::numeric, 3) AS durasi_s,
  COALESCE(k.campaign_id, 'ota-' || lpad(k.id::text, 6, '0')) AS campaign_id
FROM kampanye_ota k
LEFT JOIN ota_perangkat o ON o.kampanye_id = k.id
WHERE k.dibuat >= :awal::date::timestamptz
  AND k.dibuat < (:akhir::date + INTERVAL '1 day')::timestamptz
ORDER BY k.id ASC, o.device_id ASC;

-- 6b. Riwayat transisi keadaan OTA untuk lama rata-rata per keadaan & diagram waktu
SELECT
  r.kampanye_id,
  COALESCE(k.campaign_id, 'ota-' || lpad(r.kampanye_id::text, 6, '0')) AS campaign_id,
  r.device_id,
  r.state,
  EXTRACT(EPOCH FROM r.waktu)::double precision AS waktu_epoch_s,
  EXTRACT(EPOCH FROM k.dibuat)::double precision AS kampanye_dibuat_epoch_s
FROM riwayat_ota_status r
JOIN kampanye_ota k ON k.id = r.kampanye_id
WHERE k.dibuat >= :awal::date::timestamptz
  AND k.dibuat < (:akhir::date + INTERVAL '1 day')::timestamptz
  AND r.waktu < (:akhir::date + INTERVAL '1 day')::timestamptz
ORDER BY r.kampanye_id ASC, r.device_id ASC, r.waktu ASC, r.id ASC;

-- 7. Metadata baris dipakai vs dikecualikan
SELECT
  (SELECT COUNT(*) FROM telemetri WHERE synthetic = false AND di_luar_rentang = false AND waktu_terima >= :awal::date::timestamptz AND waktu_terima < (:akhir::date + INTERVAL '1 day')::timestamptz) AS tel_pakai,
  (SELECT COUNT(*) FROM telemetri WHERE synthetic = true OR di_luar_rentang = true OR NOT (waktu_terima >= :awal::date::timestamptz AND waktu_terima < (:akhir::date + INTERVAL '1 day')::timestamptz)) AS tel_kecuali,
  (SELECT COUNT(*) FROM kejadian WHERE synthetic = false AND waktu_terima >= :awal::date::timestamptz AND waktu_terima < (:akhir::date + INTERVAL '1 day')::timestamptz) AS kej_pakai,
  (SELECT COUNT(*) FROM kejadian WHERE synthetic = true OR NOT (waktu_terima >= :awal::date::timestamptz AND waktu_terima < (:akhir::date + INTERVAL '1 day')::timestamptz)) AS kej_kecuali;
