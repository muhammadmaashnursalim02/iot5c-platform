ALTER TABLE perangkat ADD COLUMN IF NOT EXISTS slot_aktif text;
ALTER TABLE perangkat ADD COLUMN IF NOT EXISTS alasan_state text;
ALTER TABLE perangkat ADD COLUMN IF NOT EXISTS state_diperbarui timestamptz NOT NULL DEFAULT now();
ALTER TABLE firmware ADD COLUMN IF NOT EXISTS catatan text;
ALTER TABLE ota_perangkat ADD COLUMN IF NOT EXISTS potongan_diterima integer NOT NULL DEFAULT 0;
ALTER TABLE ota_perangkat ADD COLUMN IF NOT EXISTS alasan_gagal text;
