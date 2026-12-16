#!/usr/bin/env python3
"""Tahap 3: Hitung statistik 6 kelompok Tabel 12.1, tulis .dat turunan & hasil/stat.json."""

import argparse
from datetime import datetime, timedelta, timezone
import json
import math
from pathlib import Path
import numpy as np
from scipy import stats


KODE_KEADAAN_OTA = {
    "OFFERED": 1,
    "DOWNLOADING": 2,
    "VERIFYING": 3,
    "READY_TO_BOOT": 4,
    "REBOOTING": 5,
    "SELF_TEST": 6,
    "CONFIRMED": 7,
    "FAILED": 8,
    "ROLLED_BACK": 9,
    "IDLE": 10,
}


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


def autokorelasi_lag1(vals: list[float]) -> float:
    if len(vals) < 3:
        return 0.0
    arr = np.asarray(vals, dtype=float)
    x0 = arr[:-1] - np.mean(arr[:-1])
    x1 = arr[1:] - np.mean(arr[1:])
    denom = float(np.sqrt(np.sum(x0 * x0) * np.sum(x1 * x1)))
    if denom <= 1e-12:
        return 0.0
    return round(float(np.sum(x0 * x1) / denom), 4)


def bootstrap_ci_median_diff(x: list[float], y: list[float], iters: int = 2000) -> tuple[float, float]:
    rng = np.random.default_rng(42)
    ax = np.asarray(x, dtype=float)
    ay = np.asarray(y, dtype=float)
    diffs = np.empty(iters, dtype=float)
    for i in range(iters):
        sx = rng.choice(ax, size=len(ax), replace=True)
        sy = rng.choice(ay, size=len(ay), replace=True)
        diffs[i] = np.median(sx) - np.median(sy)
    lo, hi = np.percentile(diffs, [2.5, 97.5])
    return round(float(lo), 4), round(float(hi), 4)


def bootstrap_ci_epsilon_sq(groups: list[list[float]], iters: int = 2000) -> tuple[float, float]:
    rng = np.random.default_rng(42)
    arrs = [np.asarray(g, dtype=float) for g in groups]
    k = len(arrs)
    n_tot = sum(len(a) for a in arrs)
    if n_tot <= k:
        return 0.0, 0.0
    vals = np.empty(iters, dtype=float)
    for i in range(iters):
        samp = [rng.choice(a, size=len(a), replace=True) for a in arrs]
        try:
            h_stat, _ = stats.kruskal(*samp)
            eps = max(0.0, (float(h_stat) - k + 1) / (n_tot - k))
        except ValueError:
            eps = 0.0
        vals[i] = eps
    lo, hi = np.percentile(vals, [2.5, 97.5])
    return round(float(lo), 4), round(float(hi), 4)


def hitung_ketersediaan_riwayat(
    riwayat_rows: list[list[str]],
    perangkat_rows: list[list[str]],
    awal_str: str,
    akhir_str: str,
) -> dict[str, dict]:
    try:
        awal_dt = datetime.strptime(awal_str, "%Y-%m-%d").replace(tzinfo=timezone.utc)
        akhir_dt = (datetime.strptime(akhir_str, "%Y-%m-%d") + timedelta(days=1)).replace(tzinfo=timezone.utc)
        t_start = awal_dt.timestamp()
        t_end = akhir_dt.timestamp()
    except ValueError:
        t_start, t_end = 0.0, 86400.0

    per_dev: dict[str, list[tuple[float, str]]] = {}
    for r in riwayat_rows:
        dev, t_s, kead = r[0], float(r[1]), r[2]
        per_dev.setdefault(dev, []).append((t_s, kead))

    hasil: dict[str, dict] = {}
    for dev, events in per_dev.items():
        events.sort(key=lambda x: x[0])
        before = [e for e in events if e[0] <= t_start]
        inside = [e for e in events if t_start < e[0] < t_end]

        if before:
            cur_t = t_start
            cur_state = before[-1][1]
            win_start = t_start
        elif inside:
            cur_t = inside[0][0]
            cur_state = inside[0][1]
            win_start = cur_t
            inside = inside[1:]
        else:
            continue

        daring_s = 0.0
        luring_s = 0.0
        ep_luring = 0
        for ev_t, ev_state in inside:
            dt = max(0.0, ev_t - cur_t)
            if cur_state == "online":
                daring_s += dt
            else:
                luring_s += dt
            if cur_state == "online" and ev_state != "online":
                ep_luring += 1
            cur_state = ev_state
            cur_t = ev_t

        tail_dt = max(0.0, t_end - cur_t)
        if cur_state == "online":
            daring_s += tail_dt
        else:
            luring_s += tail_dt

        if ep_luring == 0 and luring_s > 0:
            ep_luring = 1

        total_s = max(1.0, t_end - win_start)
        prop_daring = round(100.0 * daring_s / total_s, 2)
        hasil[dev] = {
            "proporsi_daring_persen": prop_daring,
            "jumlah_episode_luring": ep_luring,
            "total_daring_s": int(round(daring_s)),
            "total_luring_s": int(round(luring_s)),
        }

    for r in perangkat_rows:
        dev, kead, dur_s = r[0], r[1], int(r[4])
        if dev not in hasil:
            is_on = kead == "online"
            hasil[dev] = {
                "proporsi_daring_persen": 100.0 if is_on else 0.0,
                "jumlah_episode_luring": 0 if is_on else 1,
                "total_daring_s": dur_s if is_on else 0,
                "total_luring_s": 0 if is_on else dur_s,
            }
    return hasil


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

    # 1. Kesehatan penerimaan (per perangkat + per jam)
    pen_rows = baca_dat(dat_dir / "penerimaan_perangkat.dat")
    total_diterima = sum(int(r[1]) for r in pen_rows)
    total_ditolak = sum(int(r[2]) for r in pen_rows)
    total_duplikat = sum(int(r[3]) for r in pen_rows)
    total_upaya = total_diterima + total_ditolak + total_duplikat
    laju_penolakan = (total_ditolak / total_upaya * 100.0) if total_upaya > 0 else 0.0

    jam_rows = baca_dat(dat_dir / "penerimaan_per_jam.dat")
    per_jam = [
        {
            "jam": r[0],
            "diterima": int(r[1]),
            "ditolak": int(r[2]),
            "duplikat": int(r[3]),
        }
        for r in jam_rows
    ]

    alasan_rows = baca_dat(dat_dir / "alasan_penolakan.dat")
    surat_mati_total = sum(int(r[2]) for r in alasan_rows)
    alasan_rinci = [{"alasan": r[1], "jumlah": int(r[2])} for r in alasan_rows]

    # 2. Ketersediaan perangkat (terkini + proporsi daring & episode luring deterministik)
    perangkat_rows = baca_dat(dat_dir / "ketersediaan_perangkat.dat")
    riwayat_state_rows = baca_dat(dat_dir / "riwayat_state.dat")
    ket_riwayat = hitung_ketersediaan_riwayat(riwayat_state_rows, perangkat_rows, awal, akhir)

    jumlah_perangkat = len(perangkat_rows)
    keadaan_hitung = {"online": 0, "offline_pemberitahuan": 0, "offline_hilang": 0}
    daftar_perangkat = []
    for r in perangkat_rows:
        dev = r[0]
        keadaan = r[1]
        if keadaan in keadaan_hitung:
            keadaan_hitung[keadaan] += 1
        kr = ket_riwayat[dev]
        daftar_perangkat.append(
            {
                "device_id": dev,
                "keadaan": keadaan,
                "fw_version": r[2],
                "alasan_state": r[3],
                "durasi_state_s": int(r[4]),
                "proporsi_daring_persen": kr["proporsi_daring_persen"],
                "jumlah_episode_luring": kr["jumlah_episode_luring"],
                "total_luring_s": kr["total_luring_s"],
            }
        )

    with (dat_dir / "ketersediaan_ringkas.dat").open("w", encoding="utf-8", newline="\n") as f:
        f.write("# device_id proporsi_daring_persen episode_luring total_luring_s\n")
        if daftar_perangkat:
            for d in daftar_perangkat:
                f.write(
                    f"{d['device_id']} {d['proporsi_daring_persen']:.2f} "
                    f"{d['jumlah_episode_luring']} {d['total_luring_s']}\n"
                )
        else:
            f.write("belum_ada 0.00 0 0\n")

    # 3. Sebaran inferensi (klasifikasi per label + ringkasan lima angka regresi)
    inf_rows = baca_dat(dat_dir / "inferensi_sebaran.dat")
    total_inf = sum(int(r[3]) for r in inf_rows)
    sebaran_inf = [
        {"device_id": r[0], "fw_version": r[1], "label": r[2], "jumlah": int(r[3])}
        for r in inf_rows
    ]

    label_agregat: dict[str, int] = {}
    for item in sebaran_inf:
        lbl = str(item["label"])
        label_agregat[lbl] = label_agregat.get(lbl, 0) + int(item["jumlah"])
    with (dat_dir / "inferensi_label.dat").open("w", encoding="utf-8", newline="\n") as f:
        f.write("# idx label jumlah\n")
        if label_agregat:
            for idx, (lbl, jml) in enumerate(sorted(label_agregat.items(), key=lambda x: (-x[1], x[0])), start=1):
                f.write(f"{idx} {lbl} {jml}\n")
        else:
            f.write("1 BELUM_ADA_DATA 0\n")

    sampel_rows = baca_dat(dat_dir / "inferensi_sampel.dat")
    reg_vals = sorted(float(r[5]) for r in sampel_rows if r[3] == "regresi")
    if reg_vals:
        regresi_lima = {
            "jumlah": len(reg_vals),
            "min": round(reg_vals[0], 4),
            "q1": round(kuantil(reg_vals, 0.25), 4),
            "median": round(kuantil(reg_vals, 0.50), 4),
            "q3": round(kuantil(reg_vals, 0.75), 4),
            "maks": round(reg_vals[-1], 4),
        }
    else:
        regresi_lima = None

    # 4. Kelatenan ujung ke ujung + CDF empiris + garis vertikal p95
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

    with (dat_dir / "latensi_p95.dat").open("w", encoding="utf-8", newline="\n") as f:
        f.write("# latensi_p95_ms y\n")
        f.write(f"{lat_p95:.3f} 0.0\n")
        f.write(f"{lat_p95:.3f} 1.0\n")

    # 5. Kampanye OTA (ringkasan, lama rata-rata per keadaan, & ota_timeline.dat)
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
            "campaign_id": r[8] if len(r) > 8 else f"ota-{int(r[0]):06d}",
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

    riwayat_ota_rows = baca_dat(dat_dir / "ota_riwayat.dat")
    per_pasangan: dict[tuple[int, str, str], list[tuple[str, float, float]]] = {}
    for r in riwayat_ota_rows:
        kid = int(r[0])
        cid, dev, st_ota, t_ev, t_dibuat = r[1], r[2], r[3], float(r[4]), float(r[5])
        per_pasangan.setdefault((kid, cid, dev), []).append((st_ota, t_ev, t_dibuat))

    durasi_per_state: dict[str, list[float]] = {}
    timeline_baris: list[tuple[int, float, float, int, str]] = []
    pasangan_urut = sorted(per_pasangan.keys(), key=lambda x: (-x[0], x[2]))[:10]
    pasangan_urut_tampil = list(reversed(pasangan_urut))

    for key in sorted(per_pasangan.keys()):
        evs = per_pasangan[key]
        for idx in range(len(evs) - 1):
            st_cur, t_cur, _ = evs[idx]
            _, t_next, _ = evs[idx + 1]
            dt = max(0.0, t_next - t_cur)
            durasi_per_state.setdefault(st_cur, []).append(dt)

    for y_idx, key in enumerate(pasangan_urut_tampil):
        _, cid, dev = key
        evs = per_pasangan[key]
        t_first = evs[0][1]
        t_dibuat = evs[0][2]
        t_origin = t_dibuat if abs(t_first - t_dibuat) <= 300.0 else t_first
        label_y = f"{cid}/{dev}"
        for idx, (st_cur, t_cur, _) in enumerate(evs):
            t_start_rel = max(0.0, t_cur - t_origin)
            if idx + 1 < len(evs):
                t_end_rel = max(t_start_rel + 0.05, evs[idx + 1][1] - t_origin)
            else:
                t_end_rel = t_start_rel + 0.05
            kode = KODE_KEADAAN_OTA.get(st_cur, 10)
            timeline_baris.append((y_idx, t_start_rel, t_end_rel, kode, label_y))

    durasi_rata_keadaan = [
        {
            "keadaan": st_k,
            "jumlah_transisi": len(durs),
            "rata_rata_s": round(sum(durs) / len(durs), 4),
            "maksimum_s": round(max(durs), 4),
        }
        for st_k, durs in sorted(durasi_per_state.items())
    ]

    with (dat_dir / "ota_timeline.dat").open("w", encoding="utf-8", newline="\n") as f:
        f.write("# y_idx t_mulai_s t_selesai_s kode_keadaan label_y\n")
        if timeline_baris:
            for y_i, t0, t1, kd, lbl in timeline_baris:
                f.write(f"{y_i} {t0:.3f} {t1:.3f} {kd} {lbl}\n")
        else:
            f.write("0 0.000 0.050 10 belum_ada\n")

    # 6. Pembandingan antarperangkat pada firmware sama (uji non-parametrik + asumsi + ukuran efek + CI)
    fw_dev_lats: dict[str, dict[str, list[float]]] = {}
    for r in sampel_rows:
        dev, fw, lat_us = r[1], r[2], float(r[6])
        fw_dev_lats.setdefault(fw, {}).setdefault(dev, []).append(lat_us)

    fw_layak = [
        (fw, {d: lats for d, lats in devs.items() if len(lats) >= 3})
        for fw, devs in sorted(fw_dev_lats.items())
    ]
    fw_layak = [(fw, devs) for fw, devs in fw_layak if len(devs) >= 2]

    jumlah_pembandingan = len(fw_layak)
    alpha_terkoreksi = round(0.05 / jumlah_pembandingan, 4) if jumlah_pembandingan > 0 else None
    hasil_uji = []

    for fw, devs in fw_layak:
        dev_names = sorted(devs.keys())
        groups = [devs[d] for d in dev_names]
        autokor = {d: autokorelasi_lag1(devs[d]) for d in dev_names}
        autokor_terdeteksi = any(abs(v) > 0.3 for v in autokor.values())
        sampel_counts = {d: len(devs[d]) for d in dev_names}

        if len(groups) == 2:
            u_stat, p_val = stats.mannwhitneyu(groups[0], groups[1], alternative="two-sided")
            n1, n2 = len(groups[0]), len(groups[1])
            r_rb = abs(1.0 - (2.0 * float(u_stat)) / (n1 * n2))
            ci_lo, ci_hi = bootstrap_ci_median_diff(groups[0], groups[1])
            metode = "Mann-Whitney U (two-sided)"
            stat_val = round(float(u_stat), 4)
            efek_nama = "rank_biserial_r"
            efek_val = round(float(r_rb), 4)
            ci_ket = "Bootstrap 95% CI selisih median (us)"
        else:
            h_stat, p_val = stats.kruskal(*groups)
            k = len(groups)
            n_tot = sum(len(g) for g in groups)
            eps_sq = max(0.0, (float(h_stat) - k + 1) / (n_tot - k))
            ci_lo, ci_hi = bootstrap_ci_epsilon_sq(groups)
            metode = "Kruskal-Wallis H"
            stat_val = round(float(h_stat), 4)
            efek_nama = "epsilon_squared"
            efek_val = round(float(eps_sq), 4)
            ci_ket = "Bootstrap 95% CI epsilon^2"

        p_round = round(float(p_val), 6)
        tolak_h0 = p_val < (alpha_terkoreksi or 0.05)
        kesimpulan = (
            f"Tolak H0 pada alpha terkoreksi {alpha_terkoreksi} (p={p_round:.4f}, {efek_nama}={efek_val:.4f})"
            if tolak_h0
            else f"Data tidak cukup untuk menolak H0 pada alpha terkoreksi {alpha_terkoreksi} (p={p_round:.4f}, {efek_nama}={efek_val:.4f})"
        )
        asumsi_catatan = (
            "Peringatan: autokorelasi lag-1 |r1|>0.3 terdeteksi pada deret waktu; asumsi kemandirian antarpengamatan mungkin tidak terpenuhi."
            if autokor_terdeteksi
            else "Autokorelasi lag-1 |r1|<=0.3 pada seluruh perangkat yang dibandingkan."
        )

        hasil_uji.append(
            {
                "fw_version": fw,
                "perangkat": dev_names,
                "jumlah_sampel_per_perangkat": sampel_counts,
                "h0": f"Sebaran latensi inferensi (us) pada firmware {fw} sama di antara perangkat {', '.join(dev_names)}.",
                "h1": f"Terdapat perbedaan sebaran latensi inferensi (us) pada firmware {fw} antarperangkat.",
                "metode": metode,
                "statistik": stat_val,
                "p_value": p_round,
                "ukuran_efek_nama": efek_nama,
                "ukuran_efek": efek_val,
                "ci95_keterangan": ci_ket,
                "ci95_bawah": ci_lo,
                "ci95_atas": ci_hi,
                "autokorelasi_lag1": autokor,
                "asumsi_autokorelasi_terdeteksi": autokor_terdeteksi,
                "asumsi_catatan": asumsi_catatan,
                "kesimpulan": kesimpulan,
            }
        )

    cakupan_uji = {
        fw: {d: len(lats) for d, lats in sorted(devs.items())}
        for fw, devs in sorted(fw_dev_lats.items())
    }
    siap_uji = jumlah_pembandingan > 0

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
            "per_jam": per_jam,
        },
        "ketersediaan_perangkat": {
            "ringkasan": keadaan_hitung,
            "daftar": daftar_perangkat,
        },
        "sebaran_inferensi": {
            "total_non_sintetis": total_inf,
            "rinci": sebaran_inf,
            "regresi_lima_angka": regresi_lima,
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
            "durasi_rata_per_keadaan_s": durasi_rata_keadaan,
            "rinci": ota_rinci,
        },
        "pembandingan_antarperangkat": {
            "siap_uji": siap_uji,
            "status": "TERUJI" if siap_uji else "BELUM",
            "jumlah_pembandingan": jumlah_pembandingan,
            "alpha_terkoreksi_bonferroni": alpha_terkoreksi,
            "cakupan_sampel_per_firmware": cakupan_uji,
            "hasil_uji": hasil_uji,
            "catatan": (
                f"Uji hipotesis non-parametrik selesai untuk {jumlah_pembandingan} versi firmware dengan koreksi Bonferroni."
                if siap_uji
                else "Belum memenuhi syarat >=2 perangkat (masing-masing >=3 sampel non-sintetis) pada versi firmware yang sama."
            ),
        },
    }

    out_file.write_text(json.dumps(stat, indent=2, sort_keys=False) + "\n", encoding="utf-8")


if __name__ == "__main__":
    main()
