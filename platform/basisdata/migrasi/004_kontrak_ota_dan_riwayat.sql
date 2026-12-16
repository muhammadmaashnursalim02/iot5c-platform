-- Migrasi 004: Selaraskan kontrak OTA Lampiran B, riwayat status OTA & state perangkat, serta kolom audit kejadian.

ALTER TABLE firmware
  ADD COLUMN IF NOT EXISTS fw_version_code integer;

ALTER TABLE kampanye_ota
  ADD COLUMN IF NOT EXISTS campaign_id text UNIQUE,
  ADD COLUMN IF NOT EXISTS allow_downgrade boolean NOT NULL DEFAULT false,
  ADD COLUMN IF NOT EXISTS min_fw_version_code integer NOT NULL DEFAULT 0,
  ADD COLUMN IF NOT EXISTS timeout_unduh_s integer NOT NULL DEFAULT 300,
  ADD COLUMN IF NOT EXISTS timeout_self_test_s integer NOT NULL DEFAULT 120;

UPDATE kampanye_ota
SET campaign_id = 'ota-' || lpad(id::text, 6, '0')
WHERE campaign_id IS NULL;

CREATE TABLE IF NOT EXISTS ota_potongan_ack (
  kampanye_id bigint REFERENCES kampanye_ota(id),
  device_id text NOT NULL,
  seq integer NOT NULL,
  diterima boolean NOT NULL,
  chunk_hash_cocok boolean NOT NULL,
  waktu timestamptz NOT NULL DEFAULT now(),
  PRIMARY KEY (kampanye_id, device_id, seq)
);

CREATE TABLE IF NOT EXISTS riwayat_ota_status (
  id bigserial PRIMARY KEY,
  kampanye_id bigint REFERENCES kampanye_ota(id),
  device_id text NOT NULL,
  state text NOT NULL,
  state_sebelumnya text,
  alasan text,
  waktu timestamptz NOT NULL DEFAULT now()
);
-- Mempercepat rekap timeline transisi OTA dan perhitungan lama rata-rata per keadaan per perangkat.
CREATE INDEX IF NOT EXISTS ix_riwayat_ota_kamp_dev_waktu
  ON riwayat_ota_status(kampanye_id, device_id, waktu);

CREATE TABLE IF NOT EXISTS riwayat_state_perangkat (
  id bigserial PRIMARY KEY,
  device_id text NOT NULL,
  keadaan text NOT NULL,
  alasan text,
  waktu timestamptz NOT NULL DEFAULT now()
);
-- Mempercepat perhitungan episode luring dan proporsi waktu daring per perangkat berjendela waktu.
CREATE INDEX IF NOT EXISTS ix_riwayat_state_dev_waktu
  ON riwayat_state_perangkat(device_id, waktu);

ALTER TABLE kejadian
  ADD COLUMN IF NOT EXISTS schema_version text,
  ADD COLUMN IF NOT EXISTS mode text,
  ADD COLUMN IF NOT EXISTS ts timestamptz;

-- Mempercepat filter alarm aktif/riwayat per perangkat dalam rentang waktu dasbor dan laporan.
CREATE INDEX IF NOT EXISTS ix_kejadian_dev_waktu
  ON kejadian(device_id, waktu_terima);

-- Mempercepat agregasi jumlah dan alasan penolakan surat_mati pada jendela waktu laporan.
CREATE INDEX IF NOT EXISTS ix_surat_mati_waktu
  ON surat_mati(waktu_terima);
