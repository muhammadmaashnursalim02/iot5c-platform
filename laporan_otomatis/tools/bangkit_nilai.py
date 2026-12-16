#!/usr/bin/env python3
"""Tahap 5: Bangkitkan nilai.tex dan tabel_*.tex dari hasil/stat.json."""

import argparse
import hashlib
import json
from datetime import datetime, timezone
from pathlib import Path


def aman_latex(teks: str) -> str:
    ganti = {
        "\\": r"\textbackslash{}",
        "{": r"\{",
        "}": r"\}",
        "$": r"\$",
        "&": r"\&",
        "#": r"\#",
        "^": r"\textasciicircum{}",
        "_": r"\_",
        "~": r"\textasciitilde{}",
        "%": r"\%",
        "<": r"\textless{}",
        ">": r"\textgreater{}",
    }
    return "".join(ganti.get(c, c) for c in str(teks))


def aman_kode(teks: str) -> str:
    """Escape LaTeX sekaligus izinkan pemecahan baris setelah underscore agar tabel rapi."""
    return aman_latex(teks).replace(r"\_", r"\_\allowbreak ")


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

    reg = inf.get("regresi_lima_angka")
    if reg:
        regresi_ringkas = (
            f"n={reg['jumlah']}, min={fmt_koma(reg['min'])}, Q1={fmt_koma(reg['q1'])}, "
            f"median={fmt_koma(reg['median'])}, Q3={fmt_koma(reg['q3'])}, maks={fmt_koma(reg['maks'])}"
        )
    else:
        regresi_ringkas = "BELUM ada sampel regresi non-sintetis pada periode ini"

    ota_dur_list = ota.get("durasi_rata_per_keadaan_s") or []
    ota_dur_ringkas = (
        f"{len(ota_dur_list)} keadaan OTA memiliki rekaman transisi"
        if ota_dur_list
        else "BELUM ada rekaman transisi keadaan OTA"
    )

    jml_pem = pem.get("jumlah_pembandingan", 0)
    alpha_kor = pem.get("alpha_terkoreksi_bonferroni")
    alpha_str = fmt_koma(alpha_kor, 4) if alpha_kor is not None else "-"

    hash_tampil = f"{sha256_stat[:32]}\\newline {sha256_stat[32:]}"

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
        f"\\newcommand{{\\hashStatTampil}}{{{hash_tampil}}}",
        f"\\newcommand{{\\jumlahPerangkat}}{{{cak['jumlah_perangkat']}}}",
        f"\\newcommand{{\\barisDipakai}}{{{cak['baris_dipakai']}}}",
        f"\\newcommand{{\\barisDikecualikan}}{{{cak['baris_dikecualikan']}}}",
        f"\\newcommand{{\\pesanDiterima}}{{{kes['diterima']}}}",
        f"\\newcommand{{\\pesanDitolak}}{{{kes['ditolak']}}}",
        f"\\newcommand{{\\pesanDuplikat}}{{{kes['duplikat']}}}",
        f"\\newcommand{{\\lajuPenolakan}}{{{fmt_koma(kes['laju_penolakan_persen'])}}}",
        f"\\newcommand{{\\suratMatiTotal}}{{{kes['surat_mati_total']}}}",
        f"\\newcommand{{\\alasanTerbanyak}}{{{aman_kode(top_alasan)}}}",
        f"\\newcommand{{\\alasanTerbanyakJumlah}}{{{top_alasan_jml}}}",
        f"\\newcommand{{\\perangkatOnline}}{{{ket['online']}}}",
        f"\\newcommand{{\\perangkatOfflinePemberitahuan}}{{{ket['offline_pemberitahuan']}}}",
        f"\\newcommand{{\\perangkatOfflineHilang}}{{{ket['offline_hilang']}}}",
        f"\\newcommand{{\\inferensiNonSintetis}}{{{inf['total_non_sintetis']}}}",
        f"\\newcommand{{\\regresiRingkas}}{{{aman_latex(regresi_ringkas)}}}",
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
        f"\\newcommand{{\\otaDurasiRingkas}}{{{aman_latex(ota_dur_ringkas)}}}",
        f"\\newcommand{{\\statusPembandingan}}{{{aman_latex(pem['status'])}}}",
        f"\\newcommand{{\\jumlahPembandingan}}{{{jml_pem}}}",
        f"\\newcommand{{\\alphaTerkoreksi}}{{{alpha_str}}}",
    ]

    out_tex = Path(args.keluar)
    out_tex.parent.mkdir(parents=True, exist_ok=True)
    out_tex.write_text("\n".join(baris) + "\n", encoding="utf-8", newline="\n")
    out_dir = out_tex.parent

    # Tabel 2: Rincian perangkat & ketersediaan (proporsi daring + episode luring)
    baris_dev = []
    for d in s["ketersediaan_perangkat"]["daftar"]:
        prop_daring = fmt_koma(float(d.get("proporsi_daring_persen", 0.0)))
        ep_luring = int(d.get("jumlah_episode_luring", 0))
        baris_dev.append(
            f"\\texttt{{{aman_kode(d['device_id'])}}} & "
            f"\\texttt{{{aman_kode(d['keadaan'])}}} (\\texttt{{{aman_kode(d['alasan_state'])}}}) & "
            f"\\texttt{{{aman_kode(d['fw_version'])}}} & "
            f"{prop_daring} & "
            f"{ep_luring} & "
            f"{d['durasi_state_s']} \\\\"
        )
    if not baris_dev:
        baris_dev.append("- & Tidak ada data perangkat pada periode ini. & - & 0,00 & 0 & 0 \\\\")
    baris_dev.append("\\bottomrule")
    (out_dir / "tabel_perangkat.tex").write_text("\n".join(baris_dev) + "\n", encoding="utf-8", newline="\n")

    # Tabel 1: Rincian alasan penolakan
    baris_alasan = []
    for a in kes["alasan_penolakan"]:
        baris_alasan.append(f"\\texttt{{{aman_kode(a['alasan'])}}} & {a['jumlah']} \\\\")
    if not baris_alasan:
        baris_alasan.append("- & 0 \\\\")
    baris_alasan.append("\\bottomrule")
    (out_dir / "tabel_alasan.tex").write_text("\n".join(baris_alasan) + "\n", encoding="utf-8", newline="\n")

    # Tabel 3: Rincian inferensi non-sintetis
    baris_inf = []
    for r in inf["rinci"]:
        baris_inf.append(
            f"\\texttt{{{aman_kode(r['device_id'])}}} & "
            f"\\texttt{{{aman_kode(r['fw_version'])}}} & "
            f"\\texttt{{{aman_kode(r['label'])}}} & "
            f"{r['jumlah']} \\\\"
        )
    if not baris_inf:
        baris_inf.append("- & - & BELUM ada data inferensi non-sintetis pada periode ini. & 0 \\\\")
    baris_inf.append("\\bottomrule")
    (out_dir / "tabel_inferensi.tex").write_text("\n".join(baris_inf) + "\n", encoding="utf-8", newline="\n")

    # Tabel 4: Rincian kampanye OTA
    baris_ota = []
    for o in ota["rinci"]:
        cid = o.get("campaign_id") or f"ota-{o['kampanye_id']:06d}"
        gagal_txt = o["alasan_gagal"] if o["alasan_gagal"] not in ("", "-") else "-"
        baris_ota.append(
            f"\\texttt{{{aman_kode(cid)}}} & "
            f"\\texttt{{{aman_kode(o['versi'])}}} & "
            f"\\texttt{{{aman_kode(o['device_id'])}}} & "
            f"\\texttt{{{aman_kode(o['keadaan'])}}} & "
            f"{o['potongan_diterima']}/{o['jumlah_potongan']} & "
            f"{fmt_koma(o['durasi_s'], 2)} dtk (\\texttt{{{aman_kode(gagal_txt)}}}) \\\\"
        )
    if not baris_ota:
        baris_ota.append("- & - & - & - & 0/0 & Tidak ada kampanye OTA pada periode ini. \\\\")
    baris_ota.append("\\bottomrule")
    (out_dir / "tabel_ota.tex").write_text("\n".join(baris_ota) + "\n", encoding="utf-8", newline="\n")

    # Tabel 5: Lama rata-rata per keadaan OTA
    baris_ota_dur = []
    for item in ota_dur_list:
        baris_ota_dur.append(
            f"\\texttt{{{aman_kode(item['keadaan'])}}} & "
            f"{item['jumlah_transisi']} & "
            f"{fmt_koma(item['rata_rata_s'], 4)} & "
            f"{fmt_koma(item['maksimum_s'], 4)} \\\\"
        )
    if not baris_ota_dur:
        baris_ota_dur.append("BELUM & 0 & 0,0000 & 0,0000 \\\\")
    baris_ota_dur.append("\\bottomrule")
    (out_dir / "tabel_ota_durasi.tex").write_text("\n".join(baris_ota_dur) + "\n", encoding="utf-8", newline="\n")

    # Tabel 6: Pembandingan antarperangkat
    baris_pem = []
    for u in pem.get("hasil_uji") or []:
        stat_p = f"{fmt_koma(u['statistik'], 2)} / {fmt_koma(u['p_value'], 4)}"
        efek_txt = f"{aman_kode(u['ukuran_efek_nama'])}={fmt_koma(u['ukuran_efek'], 3)}"
        ci_txt = f"[{fmt_koma(u['ci95_bawah'], 2)}; {fmt_koma(u['ci95_atas'], 2)}]"
        cat_txt = aman_latex(f"{u['kesimpulan']} {u['asumsi_catatan']}")
        baris_pem.append(
            f"\\texttt{{{aman_kode(u['fw_version'])}}} & "
            f"{aman_latex(u['metode'])} & "
            f"{stat_p} & "
            f"{efek_txt} & "
            f"{ci_txt} & "
            f"{cat_txt} \\\\"
        )
    if not baris_pem:
        cak_teks = json.dumps(pem.get("cakupan_sampel_per_firmware") or {}, ensure_ascii=False)
        baris_pem.append(
            f"\\texttt{{BELUM}} & - & - & - & - & "
            f"{aman_latex(pem.get('catatan', ''))} "
            f"Cakupan saat ini: \\texttt{{{aman_kode(cak_teks)}}}. \\\\"
        )
    baris_pem.append("\\bottomrule")
    (out_dir / "tabel_pembandingan.tex").write_text("\n".join(baris_pem) + "\n", encoding="utf-8", newline="\n")


if __name__ == "__main__":
    main()
