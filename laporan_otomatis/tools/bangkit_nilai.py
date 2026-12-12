#!/usr/bin/env python3
"""Tahap 5: Bangkitkan nilai.tex dari hasil/stat.json."""

import argparse
import hashlib
import json
from datetime import datetime, timezone
from pathlib import Path


def aman_latex(teks: str) -> str:
    ganti = {
        "\\": r"\textbackslash{}",
        "_": r"\_",
        "%": r"\%",
        "&": r"\&",
        "#": r"\#",
        "$": r"\$",
        "{": r"\{",
        "}": r"\}",
    }
    return "".join(ganti.get(c, c) for c in str(teks))


def fmt_koma(nilai: float, desimal: int = 2) -> str:
    return f"{nilai:.{desimal}f}".replace(".", ",")


def main() -> None:
    parser = argparse.ArgumentParser()
    parser.add_argument("--stat", required=True, help="Berkas hasil/stat.json")
    parser.add_argument("--keluar", required=True, help="Berkas nilai.tex")
    parser.add_argument("--versi", default="iot5c-laporan-1.0", help="Versi pembangkit")
    args = parser.parse_args()

    stat_path = Path(args.stat)
    raw = stat_path.read_bytes()
    sha256_stat = hashlib.sha256(raw).hexdigest()
    s = json.loads(raw.decode("utf-8"))

    waktu_bangkit = datetime.now(timezone.utc).strftime("%Y-%m-%d %H:%M:%S UTC")

    kes = s["kesehatan_penerimaan"]
    ket = s["ketersediaan_perangkat"]["ringkasan"]
    lat = s["kelatenan_ms"]
    ota = s["kampanye_ota"]
    inf = s["sebaran_inferensi"]
    cak = s["cakupan"]
    per = s["periode"]
    pem = s["pembandingan_antarperangkat"]

    top_alasan = kes["alasan_penolakan"][0]["alasan"] if kes["alasan_penolakan"] else "-"
    top_alasan_jml = kes["alasan_penolakan"][0]["jumlah"] if kes["alasan_penolakan"] else 0

    baris = [
        "% DIBANGKITKAN OLEH tools/bangkit_nilai.py -- JANGAN DIEDIT MANUAL.",
        f"% sumber : {args.stat}",
        f"% periode : {per['awal']} .. {per['akhir']}",
        f"% sha256 : {sha256_stat}",
        f"\\newcommand{{\\periodeAwal}}{{{aman_latex(per['awal'])}}}",
        f"\\newcommand{{\\periodeAkhir}}{{{aman_latex(per['akhir'])}}}",
        f"\\newcommand{{\\waktuBangkit}}{{{aman_latex(waktu_bangkit)}}}",
        f"\\newcommand{{\\versiPembangkit}}{{{aman_latex(args.versi)}}}",
        f"\\newcommand{{\\hashStat}}{{{aman_latex(sha256_stat)}}}",
        f"\\newcommand{{\\jumlahPerangkat}}{{{cak['jumlah_perangkat']}}}",
        f"\\newcommand{{\\barisDipakai}}{{{cak['baris_dipakai']}}}",
        f"\\newcommand{{\\barisDikecualikan}}{{{cak['baris_dikecualikan']}}}",
        f"\\newcommand{{\\pesanDiterima}}{{{kes['diterima']}}}",
        f"\\newcommand{{\\pesanDitolak}}{{{kes['ditolak']}}}",
        f"\\newcommand{{\\pesanDuplikat}}{{{kes['duplikat']}}}",
        f"\\newcommand{{\\lajuPenolakan}}{{{fmt_koma(kes['laju_penolakan_persen'])}}}",
        f"\\newcommand{{\\suratMatiTotal}}{{{kes['surat_mati_total']}}}",
        f"\\newcommand{{\\alasanTerbanyak}}{{{aman_latex(top_alasan)}}}",
        f"\\newcommand{{\\alasanTerbanyakJumlah}}{{{top_alasan_jml}}}",
        f"\\newcommand{{\\perangkatOnline}}{{{ket['online']}}}",
        f"\\newcommand{{\\perangkatOfflinePemberitahuan}}{{{ket['offline_pemberitahuan']}}}",
        f"\\newcommand{{\\perangkatOfflineHilang}}{{{ket['offline_hilang']}}}",
        f"\\newcommand{{\\inferensiNonSintetis}}{{{inf['total_non_sintetis']}}}",
        f"\\newcommand{{\\latensiSampel}}{{{lat['jumlah_sampel']}}}",
        f"\\newcommand{{\\latensiMedian}}{{{fmt_koma(lat['median'])}}}",
        f"\\newcommand{{\\latensiPsembilanlima}}{{{fmt_koma(lat['p95'])}}}",
        f"\\newcommand{{\\latensiMaksimum}}{{{fmt_koma(lat['maksimum'])}}}",
        f"\\newcommand{{\\kampanyeOtaTotal}}{{{ota['jumlah_kampanye']}}}",
        f"\\newcommand{{\\kampanyeOtaSasaran}}{{{ota['sasaran']}}}",
        f"\\newcommand{{\\kampanyeOtaBerhasil}}{{{ota['berhasil']}}}",
        f"\\newcommand{{\\kampanyeOtaGagal}}{{{ota['gagal']}}}",
        f"\\newcommand{{\\kampanyeOtaRollback}}{{{ota['rollback']}}}",
        f"\\newcommand{{\\kampanyeOtaProses}}{{{ota['dalam_proses']}}}",
        f"\\newcommand{{\\statusPembandingan}}{{{aman_latex(pem['status'])}}}",
    ]

    out_tex = Path(args.keluar)
    out_tex.write_text("\n".join(baris) + "\n", encoding="utf-8", newline="\n")

    out_dir = out_tex.parent

    # Tabel rincian perangkat
    baris_dev = []
    for d in s["ketersediaan_perangkat"]["daftar"]:
        baris_dev.append(
            f"\\texttt{{{aman_latex(d['device_id'])}}} & "
            f"\\texttt{{{aman_latex(d['keadaan'])}}} & "
            f"\\texttt{{{aman_latex(d['fw_version'])}}} & "
            f"\\texttt{{{aman_latex(d['alasan_state'])}}} & "
            f"{d['durasi_state_s']} \\\\"
        )
    if not baris_dev:
        baris_dev.append("\\multicolumn{5}{c}{Tidak ada data perangkat pada periode ini.} \\\\")
    baris_dev.append("\\bottomrule")
    (out_dir / "tabel_perangkat.tex").write_text("\n".join(baris_dev) + "\n", encoding="utf-8", newline="\n")

    # Tabel rincian alasan penolakan
    baris_alasan = []
    for a in kes["alasan_penolakan"]:
        baris_alasan.append(f"\\texttt{{{aman_latex(a['alasan'])}}} & {a['jumlah']} \\\\")
    if not baris_alasan:
        baris_alasan.append("\\multicolumn{2}{c}{Tidak ada surat mati pada periode ini.} \\\\")
    baris_alasan.append("\\bottomrule")
    (out_dir / "tabel_alasan.tex").write_text("\n".join(baris_alasan) + "\n", encoding="utf-8", newline="\n")

    # Tabel rincian inferensi non-sintetis
    baris_inf = []
    for r in inf["rinci"]:
        baris_inf.append(
            f"\\texttt{{{aman_latex(r['device_id'])}}} & "
            f"\\texttt{{{aman_latex(r['fw_version'])}}} & "
            f"\\texttt{{{aman_latex(r['label'])}}} & "
            f"{r['jumlah']} \\\\"
        )
    if not baris_inf:
        baris_inf.append("\\multicolumn{4}{c}{BELUM ada data inferensi non-sintetis pada periode ini.} \\\\")
    baris_inf.append("\\bottomrule")
    (out_dir / "tabel_inferensi.tex").write_text("\n".join(baris_inf) + "\n", encoding="utf-8", newline="\n")

    # Tabel rincian kampanye OTA
    baris_ota = []
    for o in ota["rinci"]:
        baris_ota.append(
            f"{o['kampanye_id']} & "
            f"\\texttt{{{aman_latex(o['versi'])}}} & "
            f"\\texttt{{{aman_latex(o['device_id'])}}} & "
            f"\\texttt{{{aman_latex(o['keadaan'])}}} & "
            f"{o['potongan_diterima']}/{o['jumlah_potongan']} & "
            f"{fmt_koma(o['durasi_s'], 2)} & "
            f"\\texttt{{{aman_latex(o['alasan_gagal'])}}} \\\\"
        )
    if not baris_ota:
        baris_ota.append("\\multicolumn{7}{c}{Tidak ada kampanye OTA pada periode ini.} \\\\")
    baris_ota.append("\\bottomrule")
    (out_dir / "tabel_ota.tex").write_text("\n".join(baris_ota) + "\n", encoding="utf-8", newline="\n")


if __name__ == "__main__":
    main()
