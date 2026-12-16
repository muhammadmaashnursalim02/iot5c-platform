#!/usr/bin/env python3
"""Tahap 3: Hitung statistik wajib Tabel 12.1, tulis latensi_cdf.dat & hasil/stat.json."""

import argparse
import json
import math
from pathlib import Path


def baca_dat(jalur: Path) -> list[list[str]]:
    if not jalur.exists():
        return []
    hasil = []
    for baris in jalur.read_text(encoding="utf-8").splitlines():
        s = baris.strip()
        if not s or s.startswith("#"):
            continue
        hasil.append(s.split())
    return hasil


def kuantil(nilai_urut: list[float], p: float) -> float:
    if not nilai_urut:
        return 0.0
    if len(nilai_urut) == 1:
        return nilai_urut[0]
    pos = (len(nilai_urut) - 1) * p
    bawah = math.floor(pos)
    atas = math.ceil(pos)
    if bawah == atas:
        return nilai_urut[bawah]
    return nilai_urut[bawah] + (nilai_urut[atas] - nilai_urut[bawah]) * (pos - bawah)


def main() -> None:
    parser = argparse.ArgumentParser()
    parser.add_argument("--masukan", required=True, help="Direktori dat/")
    parser.add_argument("--keluar", required=True, help="Berkas keluaran hasil/stat.json")
    args = parser.parse_args()

    dat_dir = Path(args.masukan)
    out_file = Path(args.keluar)
    out_file.parent.mkdir(parents=True, exist_ok=True)

    meta_rows = baca_dat(dat_dir / "metadata_cakupan.dat")
    if meta_rows:
        awal, akhir, tel_pakai, tel_kec, kej_pakai, kej_kec = meta_rows[0]
        baris_dipakai = int(tel_pakai) + int(kej_pakai)
        baris_dikecualikan = int(tel_kec) + int(kej_kec)
    else:
        awal, akhir = "0000-00-00", "0000-00-00"
        baris_dipakai, baris_dikecualikan = 0, 0

    # 1. Kesehatan penerimaan
    pen_rows = baca_dat(dat_dir / "penerimaan_perangkat.dat")
    total_diterima = sum(int(r[1]) for r in pen_rows)
    total_ditolak = sum(int(r[2]) for r in pen_rows)
    total_duplikat = sum(int(r[3]) for r in pen_rows)
    total_upaya = total_diterima + total_ditolak + total_duplikat
    laju_penolakan = (total_ditolak / total_upaya * 100.0) if total_upaya > 0 else 0.0

    alasan_rows = baca_dat(dat_dir / "alasan_penolakan.dat")
    surat_mati_total = sum(int(r[2]) for r in alasan_rows)
    alasan_rinci = [{"alasan": r[1], "jumlah": int(r[2])} for r in alasan_rows]

    # 2. Ketersediaan perangkat
    perangkat_rows = baca_dat(dat_dir / "ketersediaan_perangkat.dat")
    jumlah_perangkat = len(perangkat_rows)
    keadaan_hitung = {"online": 0, "offline_pemberitahuan": 0, "offline_hilang": 0}
    daftar_perangkat = []
    for r in perangkat_rows:
        keadaan = r[1]
        if keadaan in keadaan_hitung:
            keadaan_hitung[keadaan] += 1
        daftar_perangkat.append(
            {
                "device_id": r[0],
                "keadaan": keadaan,
                "fw_version": r[2],
                "alasan_state": r[3],
                "durasi_state_s": int(r[4]),
            }
        )

    # 3. Sebaran inferensi
    inf_rows = baca_dat(dat_dir / "inferensi_sebaran.dat")
    total_inf = sum(int(r[3]) for r in inf_rows)
    sebaran_inf = [
        {"device_id": r[0], "fw_version": r[1], "label": r[2], "jumlah": int(r[3])}
        for r in inf_rows
    ]

    # 4. Kelatenan ujung ke ujung + CDF empiris (dihitung di tahap statistik, bukan di gnuplot)
    lat_rows = baca_dat(dat_dir / "latensi.dat")
    lat_nilai = sorted(float(r[0]) for r in lat_rows)
    lat_n = len(lat_nilai)
    lat_median = kuantil(lat_nilai, 0.50)
    lat_p95 = kuantil(lat_nilai, 0.95)
    lat_maks = max(lat_nilai) if lat_nilai else 0.0

    with (dat_dir / "latensi_cdf.dat").open("w", encoding="utf-8", newline="\n") as f:
        f.write("# latensi_ms proporsi_kumulatif\n")
        if lat_nilai:
            for idx, val in enumerate(lat_nilai, start=1):
                f.write(f"{val:.3f} {idx / lat_n:.6f}\n")
        else:
            f.write("0.000 0.000000\n")

    # 5. Kampanye OTA
    ota_rows = baca_dat(dat_dir / "ota_kampanye.dat")
    kampanye_ids = sorted({int(r[0]) for r in ota_rows})
    ota_sasaran = len(ota_rows)
    ota_berhasil = sum(1 for r in ota_rows if r[4] == "CONFIRMED")
    ota_gagal = sum(1 for r in ota_rows if r[4] == "FAILED")
    ota_rollback = sum(1 for r in ota_rows if r[4] == "ROLLED_BACK")
    ota_proses = sum(
        1
        for r in ota_rows
        if r[4] in {"OFFERED", "DOWNLOADING", "VERIFYING", "READY_TO_BOOT", "REBOOTING", "SELF_TEST"}
    )
    ota_rinci = [
        {
            "kampanye_id": int(r[0]),
            "versi": r[1],
            "jumlah_potongan": int(r[2]),
            "device_id": r[3],
            "keadaan": r[4],
            "potongan_diterima": int(r[5]),
            "alasan_gagal": r[6],
            "durasi_s": float(r[7]),
        }
        for r in ota_rows
    ]

    # 6. Pembandingan antarperangkat dengan firmware sama
    fw_perangkat: dict[str, set[str]] = {}
    for item in sebaran_inf:
        fw = str(item["fw_version"])
        if fw not in fw_perangkat:
            fw_perangkat[fw] = set()
        fw_perangkat[fw].add(str(item["device_id"]))
    pembandingan_siap = any(len(devs) >= 2 and total_inf >= 10 for devs in fw_perangkat.values())

    stat = {
        "periode": {"awal": awal, "akhir": akhir},
        "cakupan": {
            "jumlah_perangkat": jumlah_perangkat,
            "baris_dipakai": baris_dipakai,
            "baris_dikecualikan": baris_dikecualikan,
        },
        "kesehatan_penerimaan": {
            "diterima": total_diterima,
            "ditolak": total_ditolak,
            "duplikat": total_duplikat,
            "laju_penolakan_persen": round(laju_penolakan, 2),
            "surat_mati_total": surat_mati_total,
            "alasan_penolakan": alasan_rinci,
        },
        "ketersediaan_perangkat": {
            "ringkasan": keadaan_hitung,
            "daftar": daftar_perangkat,
        },
        "sebaran_inferensi": {
            "total_non_sintetis": total_inf,
            "rinci": sebaran_inf,
        },
        "kelatenan_ms": {
            "jumlah_sampel": lat_n,
            "median": round(lat_median, 2),
            "p95": round(lat_p95, 2),
            "maksimum": round(lat_maks, 2),
        },
        "kampanye_ota": {
            "jumlah_kampanye": len(kampanye_ids),
            "sasaran": ota_sasaran,
            "berhasil": ota_berhasil,
            "gagal": ota_gagal,
            "rollback": ota_rollback,
            "dalam_proses": ota_proses,
            "rinci": ota_rinci,
        },
        "pembandingan_antarperangkat": {
            "siap_uji": pembandingan_siap,
            "status": "TERUJI" if pembandingan_siap else "BELUM",
            "catatan": "Belum memenuhi jumlah sampel non-sintetis per firmware untuk uji hipotesis.",
        },
    }

    out_file.write_text(json.dumps(stat, indent=2, sort_keys=False) + "\n", encoding="utf-8")


if __name__ == "__main__":
    main()
