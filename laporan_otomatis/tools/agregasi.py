#!/usr/bin/env python3
"""Tahap 1 & 2: Kueri DB iot5c dan tulis berkas .dat ke laporan_otomatis/dat/."""

import argparse
import os
import shutil
import subprocess
from pathlib import Path


def cari_psql() -> str:
    p = shutil.which("psql")
    if p:
        return p
    kandidat = Path(r"C:\Program Files\PostgreSQL\16\bin\psql.exe")
    if kandidat.exists():
        return str(kandidat)
    raise FileNotFoundError("psql.exe tidak ditemukan")


def muat_db_url(root_proyek: Path) -> str:
    url = os.environ.get("DATABASE_URL")
    if url:
        return url
    env_file = root_proyek / ".env"
    if env_file.exists():
        for baris in env_file.read_text(encoding="utf-8").splitlines():
            baris = baris.strip()
            if not baris or baris.startswith("#") or "=" not in baris:
                continue
            k, v = baris.split("=", 1)
            if k.strip() == "DATABASE_URL":
                return v.strip().strip('"').strip("'")
    raise RuntimeError("DATABASE_URL tidak ditemukan di lingkungan atau .env")


def jalankan_sql(psql_bin: str, db_url: str, sql: str) -> list[list[str]]:
    r = subprocess.run(
        [psql_bin, "-d", db_url, "-At", "-F", "\t", "-c", sql],
        capture_output=True,
        text=True,
        encoding="utf-8",
        check=False,
    )
    if r.returncode != 0:
        raise RuntimeError(f"psql gagal ({r.returncode}): {r.stderr.strip()}")
    hasil = []
    for baris in r.stdout.splitlines():
        if baris.strip():
            hasil.append(baris.split("\t"))
    return hasil


def aman_teks(teks: str) -> str:
    return "".join(ch if ch.isalnum() or ch in "-_.:/" else "_" for ch in teks)


def main() -> None:
    parser = argparse.ArgumentParser()
    parser.add_argument("--awal", required=True, help="Tanggal awal YYYY-MM-DD")
    parser.add_argument("--akhir", required=True, help="Tanggal akhir YYYY-MM-DD")
    parser.add_argument("--keluar", required=True, help="Direktori keluaran dat/")
    args = parser.parse_args()

    akar = Path(__file__).resolve().parents[2]
    psql_bin = cari_psql()
    db_url = muat_db_url(akar)
    out_dir = Path(args.keluar)
    out_dir.mkdir(parents=True, exist_ok=True)

    awal = aman_teks(args.awal)
    akhir = aman_teks(args.akhir)
    rentang_jam = f"jam >= '{awal}'::date::timestamptz AND jam < ('{akhir}'::date + INTERVAL '1 day')::timestamptz"
    rentang_terima = f"waktu_terima >= '{awal}'::date::timestamptz AND waktu_terima < ('{akhir}'::date + INTERVAL '1 day')::timestamptz"
    rentang_ota = f"k.dibuat >= '{awal}'::date::timestamptz AND k.dibuat < ('{akhir}'::date + INTERVAL '1 day')::timestamptz"

    # 1. Kesehatan penerimaan per perangkat
    rows = jalankan_sql(
        psql_bin,
        db_url,
        f"""
        SELECT device_id,
               COALESCE(SUM(diterima), 0),
               COALESCE(SUM(ditolak), 0),
               COALESCE(SUM(duplikat), 0)
        FROM penghitung
        WHERE {rentang_jam}
        GROUP BY device_id
        ORDER BY device_id;
        """,
    )
    with (out_dir / "penerimaan_perangkat.dat").open("w", encoding="utf-8", newline="\n") as f:
        f.write("# device_id diterima ditolak duplikat\n")
        for r in rows:
            f.write(f"{aman_teks(r[0])} {r[1]} {r[2]} {r[3]}\n")

    # 2. Alasan penolakan (surat mati)
    rows = jalankan_sql(
        psql_bin,
        db_url,
        f"""
        SELECT alasan, COUNT(*)
        FROM surat_mati
        WHERE {rentang_terima}
        GROUP BY alasan
        ORDER BY COUNT(*) DESC, alasan ASC;
        """,
    )
    with (out_dir / "alasan_penolakan.dat").open("w", encoding="utf-8", newline="\n") as f:
        f.write("# idx alasan jumlah\n")
        for idx, r in enumerate(rows, start=1):
            f.write(f"{idx} {aman_teks(r[0])} {r[1]}\n")

    # 3. Ketersediaan perangkat
    rows = jalankan_sql(
        psql_bin,
        db_url,
        f"""
        SELECT device_id,
               COALESCE(keadaan, 'tidak_diketahui'),
               COALESCE(fw_version, '-'),
               COALESCE(alasan_state, '-'),
               GREATEST(0, EXTRACT(EPOCH FROM (('{akhir}'::date + INTERVAL '1 day')::timestamptz - state_diperbarui))::bigint)
        FROM perangkat
        ORDER BY device_id;
        """,
    )
    with (out_dir / "ketersediaan_perangkat.dat").open("w", encoding="utf-8", newline="\n") as f:
        f.write("# device_id keadaan fw_version alasan_state durasi_state_s\n")
        for r in rows:
            f.write(f"{aman_teks(r[0])} {aman_teks(r[1])} {aman_teks(r[2])} {aman_teks(r[3])} {r[4]}\n")

    # 4. Kelatenan ujung ke ujung (hanya synthetic = false, dalam rentang, ts_sync = true)
    rows = jalankan_sql(
        psql_bin,
        db_url,
        f"""
        SELECT id,
               device_id,
               topik,
               ROUND(GREATEST(0.0, EXTRACT(EPOCH FROM (waktu_terima - ts)) * 1000.0)::numeric, 3)
        FROM telemetri
        WHERE synthetic = false
          AND di_luar_rentang = false
          AND ts_sync = true
          AND ts IS NOT NULL
          AND {rentang_terima}
        ORDER BY 4 ASC, id ASC;
        """,
    )
    with (out_dir / "latensi.dat").open("w", encoding="utf-8", newline="\n") as f:
        f.write("# latensi_ms id device_id topik\n")
        for r in rows:
            f.write(f"{r[3]} {r[0]} {aman_teks(r[1])} {aman_teks(r[2])}\n")

    # 5. Sebaran inferensi (synthetic = false, di_luar_rentang = false) + cacah baris dipakai/dikecualikan
    rows = jalankan_sql(
        psql_bin,
        db_url,
        f"""
        SELECT device_id,
               COALESCE(fw_version, '-'),
               COALESCE(muatan->>'label', 'tanpa_label'),
               COUNT(*)
        FROM telemetri
        WHERE topik = 'telemetry/inference'
          AND synthetic = false
          AND di_luar_rentang = false
          AND {rentang_terima}
        GROUP BY device_id, fw_version, muatan->>'label'
        ORDER BY device_id, fw_version, 3;
        """,
    )
    with (out_dir / "inferensi_sebaran.dat").open("w", encoding="utf-8", newline="\n") as f:
        f.write("# device_id fw_version label jumlah\n")
        for r in rows:
            f.write(f"{aman_teks(r[0])} {aman_teks(r[1])} {aman_teks(r[2])} {r[3]}\n")

    # 6. Kampanye OTA
    rows = jalankan_sql(
        psql_bin,
        db_url,
        f"""
        SELECT k.id,
               k.versi,
               k.jumlah_potongan,
               COALESCE(o.device_id, '-'),
               COALESCE(o.keadaan, '-'),
               COALESCE(o.potongan_diterima, 0),
               COALESCE(o.alasan_gagal, '-'),
               ROUND(GREATEST(0.0, EXTRACT(EPOCH FROM (COALESCE(o.diperbarui, k.dibuat) - k.dibuat)))::numeric, 3)
        FROM kampanye_ota k
        LEFT JOIN ota_perangkat o ON o.kampanye_id = k.id
        WHERE {rentang_ota}
        ORDER BY k.id ASC, o.device_id ASC;
        """,
    )
    with (out_dir / "ota_kampanye.dat").open("w", encoding="utf-8", newline="\n") as f:
        f.write("# kampanye_id versi jumlah_potongan device_id keadaan potongan_diterima alasan_gagal durasi_s\n")
        for r in rows:
            f.write(
                f"{r[0]} {aman_teks(r[1])} {r[2]} {aman_teks(r[3])} "
                f"{aman_teks(r[4])} {r[5]} {aman_teks(r[6])} {r[7]}\n"
            )

    # 7. Metadata baris dipakai vs dikecualikan
    meta_rows = jalankan_sql(
        psql_bin,
        db_url,
        f"""
        SELECT
          (SELECT COUNT(*) FROM telemetri WHERE synthetic = false AND di_luar_rentang = false AND {rentang_terima}),
          (SELECT COUNT(*) FROM telemetri WHERE synthetic = true OR di_luar_rentang = true OR NOT ({rentang_terima})),
          (SELECT COUNT(*) FROM kejadian WHERE synthetic = false AND {rentang_terima}),
          (SELECT COUNT(*) FROM kejadian WHERE synthetic = true OR NOT ({rentang_terima}));
        """,
    )
    m = meta_rows[0] if meta_rows else ["0", "0", "0", "0"]
    with (out_dir / "metadata_cakupan.dat").open("w", encoding="utf-8", newline="\n") as f:
        f.write("# awal akhir tel_pakai tel_kecuali kej_pakai kej_kecuali\n")
        f.write(f"{awal} {akhir} {m[0]} {m[1]} {m[2]} {m[3]}\n")


if __name__ == "__main__":
    main()
