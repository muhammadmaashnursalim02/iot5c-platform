-- PostgreSQL. Telemetri terpisah dari kejadian. Unik (device_id,msg_id) di DB.
CREATE TABLE IF NOT EXISTS perangkat(
 device_id text PRIMARY KEY,
 tenant text,
 fw_version text,
 slot_aktif text,
 terakhir_terlihat timestamptz,
 alasan_state text,
 state_diperbarui timestamptz NOT NULL DEFAULT now(),
 keadaan text CHECK (keadaan IN ('online','offline_pemberitahuan','offline_hilang'))
);
CREATE TABLE IF NOT EXISTS telemetri(
 id bigserial PRIMARY KEY, device_id text NOT NULL, msg_id text NOT NULL, topik text NOT NULL,
 schema_version text NOT NULL, ts timestamptz, ts_sync boolean NOT NULL, waktu_terima timestamptz NOT NULL DEFAULT now(),
 uptime_ms bigint, fw_version text, mode text NOT NULL, synthetic boolean NOT NULL DEFAULT false,
 di_luar_rentang boolean NOT NULL DEFAULT false, muatan jsonb NOT NULL,
 UNIQUE(device_id,msg_id) );
CREATE INDEX IF NOT EXISTS ix_tel_dev_waktu ON telemetri(device_id, waktu_terima);
CREATE TABLE IF NOT EXISTS kejadian(
 id bigserial PRIMARY KEY, device_id text NOT NULL, msg_id text NOT NULL, jenis text, tingkat text,
 waktu_terima timestamptz NOT NULL DEFAULT now(), synthetic boolean NOT NULL DEFAULT false, muatan jsonb NOT NULL,
 UNIQUE(device_id,msg_id) );
CREATE TABLE IF NOT EXISTS surat_mati(
 id bigserial PRIMARY KEY, muatan bytea NOT NULL, alasan text NOT NULL, topik text NOT NULL,
 versi_skema text, waktu_terima timestamptz NOT NULL DEFAULT now() );
CREATE TABLE IF NOT EXISTS penghitung(
 device_id text NOT NULL, jam timestamptz NOT NULL, diterima bigint DEFAULT 0, ditolak bigint DEFAULT 0, duplikat bigint DEFAULT 0,
 PRIMARY KEY(device_id,jam) );
CREATE TABLE IF NOT EXISTS firmware(
 versi text PRIMARY KEY, sha256 text NOT NULL, ukuran bigint NOT NULL, catatan text, diunggah timestamptz DEFAULT now() );
CREATE TABLE IF NOT EXISTS kampanye_ota(
 id bigserial PRIMARY KEY, versi text REFERENCES firmware(versi), ukuran_potongan integer NOT NULL DEFAULT 1024, jumlah_potongan integer NOT NULL DEFAULT 0, dibuat timestamptz DEFAULT now() );
CREATE TABLE IF NOT EXISTS ota_perangkat(
 kampanye_id bigint REFERENCES kampanye_ota(id), device_id text, keadaan text NOT NULL,
 potongan_diterima integer NOT NULL DEFAULT 0, alasan_gagal text,
 state_diperbarui timestamptz NOT NULL DEFAULT now(),
 diperbarui timestamptz DEFAULT now(),
 PRIMARY KEY(kampanye_id,device_id) );
