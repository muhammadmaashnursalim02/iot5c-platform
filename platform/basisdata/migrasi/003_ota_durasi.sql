ALTER TABLE kampanye_ota ADD COLUMN IF NOT EXISTS ukuran_potongan integer NOT NULL DEFAULT 1024;
ALTER TABLE kampanye_ota ADD COLUMN IF NOT EXISTS jumlah_potongan integer NOT NULL DEFAULT 0;
ALTER TABLE ota_perangkat ADD COLUMN IF NOT EXISTS state_diperbarui timestamptz NOT NULL DEFAULT now();
