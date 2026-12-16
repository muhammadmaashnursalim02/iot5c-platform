-- Kueri acuan agregasi laporan otomatis Kelas 5C.
-- Parameter periode: :awal (timestamptz inklusif), :akhir (timestamptz eksklusif + 1 hari).
-- Seluruh kueri telemetri dan kejadian menyaring synthetic = false untuk statistik akhir.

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
  EXTRACT(EPOCH FROM ((:akhir::date + INTERVAL '1 day')::timestamptz - state_diperbarui))::bigint AS durasi_state_s
FROM perangkat
ORDER BY device_id;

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
ORDER BY latensi_ms ASC;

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
ORDER BY device_id, label;

-- 6. Ringkasan kampanye OTA
SELECT
  k.id,
  k.versi,
  k.jumlah_potongan,
  COALESCE(o.device_id, '-') AS device_id,
  COALESCE(o.keadaan, '-') AS keadaan,
  COALESCE(o.potongan_diterima, 0) AS potongan_diterima,
  COALESCE(o.alasan_gagal, '-') AS alasan_gagal,
  EXTRACT(EPOCH FROM (COALESCE(o.diperbarui, k.dibuat) - k.dibuat))::double precision AS durasi_s
FROM kampanye_ota k
LEFT JOIN ota_perangkat o ON o.kampanye_id = k.id
WHERE k.dibuat >= :awal::date::timestamptz
  AND k.dibuat < (:akhir::date + INTERVAL '1 day')::timestamptz
ORDER BY k.id ASC, o.device_id ASC;
