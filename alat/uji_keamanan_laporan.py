#!/usr/bin/env python3
"""Uji keamanan & reproduktibilitas rantai laporan otomatis:
- T-SEC-01: Muatan berisi karakter khusus LaTeX tidak merusak pembangkitan PDF
- T-SEC-02: Muatan berisi pola perintah shell & \\write18 tidak dieksekusi
- T-REP-02: Dua kali run jalankan.sh atas periode sama menghasilkan stat.json SHA-256 identik
- T-SEC-04: Pemindaian berkas terlacak dan riwayat commit Git bebas kredensial/kunci privat
"""

import hashlib
import json
import os
import re
import subprocess
import sys
import tempfile
import time
from pathlib import Path
from urllib.parse import urlparse
import paho.mqtt.client as mqtt

ROOT = Path(__file__).resolve().parent.parent
GIT_BASH = r"C:\Program Files\Git\bin\bash.exe"
PSQL = r"C:\Program Files\PostgreSQL\16\bin\psql.exe"


def load_env() -> dict[str, str]:
    d = {}
    for line in (ROOT / ".env").read_text(encoding="utf-8").splitlines():
        s = line.strip()
        if s and not s.startswith("#") and "=" in s:
            k, v = s.split("=", 1)
            d[k.strip()] = v.strip().strip("\"'")
    return d


def run_jalankansh(awal: str, akhir: str) -> None:
    r = subprocess.run(
        [GIT_BASH, "laporan_otomatis/jalankan.sh", awal, akhir],
        cwd=str(ROOT),
        capture_output=True,
        text=True,
        encoding="utf-8",
        check=False,
    )
    if r.returncode != 0:
        raise RuntimeError(f"jalankan.sh gagal ({r.returncode}):\n{r.stdout}\n{r.stderr}")


def sql_exec(db_url: str, query: str) -> str:
    r = subprocess.run(
        [PSQL, "-d", db_url, "-At", "-F", "|", "-c", query],
        capture_output=True,
        text=True,
        encoding="utf-8",
        check=False,
    )
    if r.returncode != 0:
        raise RuntimeError(f"psql gagal: {r.stderr.strip()}")
    return r.stdout.strip()


def sha256_file(p: Path) -> str:
    return hashlib.sha256(p.read_bytes()).hexdigest()


def cek_log_bersih(log_path: Path) -> None:
    txt = log_path.read_text(encoding="utf-8", errors="replace")
    bad = []
    for ln in txt.splitlines():
        if ln.startswith("!") or re.search(r"Citation .* undefined|Reference .* undefined", ln):
            bad.append(ln)
    if bad:
        raise AssertionError("Error/undefined ditemukan di log LaTeX:\n" + "\n".join(bad[:10]))


def main() -> None:
    env = load_env()
    db_url = env["DATABASE_URL"]
    host = env.get("MQTT_HOST", "127.0.0.1")
    port = int(env.get("MQTT_PORT", "1884"))
    tenant = env.get("TENANT", "uji")
    devs = dict(x.split(":", 1) for x in env["MQTT_DEVICES"].split(",") if ":" in x)
    dev = "g00-b02"
    dev_pass = devs[dev]

    awal, akhir = "2026-12-11", "2026-12-17"
    run_tag = str(time.time_ns() // 1_000_000)
    inj_msg_id = f"sec-inj-{run_tag}"
    marker_file = ROOT / "pwned_sec.txt"
    temp_marker = Path(tempfile.gettempdir()) / "pwned_sec.txt"
    for mp in (marker_file, temp_marker):
        if mp.exists():
            mp.unlink()

    max_rs_id = int(sql_exec(db_url, "SELECT COALESCE(MAX(id),0) FROM riwayat_state_perangkat;").splitlines()[-1])
    prev_dev = sql_exec(
        db_url,
        f"SELECT fw_version, slot_aktif, keadaan, alasan_state, terakhir_terlihat::text, state_diperbarui::text "
        f"FROM perangkat WHERE device_id='{dev}';",
    )

    # 1. T-SEC-01 & T-SEC-02: Kirim muatan injeksi karakter khusus LaTeX & pola perintah shell
    payload_inj = {
        "schema_version": "1.0",
        "device_id": dev,
        "msg_id": inj_msg_id,
        "ts": time.strftime("%Y-%m-%dT%H:%M:%SZ", time.gmtime()),
        "ts_sync": True,
        "uptime_ms": 15000,
        "fw_version": "1.2.0",
        "mode": "live",
        "synthetic": False,
        "model_id": "kopi_svm_v1",
        "tugas": "klasifikasi",
        "label": r"a&b_c%d#e$f^g~h{i}\write18{echo PWNED > pwned_sec.txt}$(whoami)",
        "skor": [0.85, 0.15],
        "latensi_inferensi_us": 410,
    }
    cli = mqtt.Client(mqtt.CallbackAPIVersion.VERSION2, client_id=f"uji-sec-{run_tag}")
    cli.username_pw_set(dev, dev_pass)
    cli.connect(host, port, 30)
    cli.loop_start()
    cli.publish(f"iot5/{tenant}/{dev}/telemetry/inference", json.dumps(payload_inj), qos=1).wait_for_publish()
    cli.loop_stop()
    cli.disconnect()
    time.sleep(1.5)

    jml_masuk = int(sql_exec(db_url, f"SELECT count(*) FROM telemetri WHERE msg_id='{inj_msg_id}';").splitlines()[-1])
    assert jml_masuk == 1, f"Muatan T-SEC seharusnya masuk ke DB (dapat {jml_masuk})"

    try:
        run_jalankansh(awal, akhir)
        assert not marker_file.exists() and not temp_marker.exists(), "TERDETEKSI EKSEKUSI SHELL/WRITE18!"
        pdf_path = ROOT / "hasil" / "laporan_20261217.pdf"
        log_path = ROOT / "hasil" / "laporan_20261217.log"
        assert pdf_path.exists() and pdf_path.stat().st_size > 1024
        cek_log_bersih(log_path)
    finally:
        # Bersihkan jejak uji injeksi & pulihkan state perangkat agar watchdog 90s tidak mengubah stat.json saat T-REP-02
        sql_exec(db_url, f"DELETE FROM telemetri WHERE msg_id='{inj_msg_id}';")
        sql_exec(db_url, f"DELETE FROM riwayat_state_perangkat WHERE id > {max_rs_id} AND device_id='{dev}';")
        if prev_dev and "|" in prev_dev:
            pfw, pslot, pkead, palas, pts, pupd = prev_dev.split("|")
            sql_exec(
                db_url,
                f"UPDATE perangkat SET fw_version='{pfw}', slot_aktif='{pslot}', keadaan='{pkead}', "
                f"alasan_state='{palas}', terakhir_terlihat='{pts}'::timestamptz, state_diperbarui='{pupd}'::timestamptz "
                f"WHERE device_id='{dev}';",
            )

    # 2. T-REP-02: Dua kali menjalankan atas periode sama menghasilkan stat.json SHA-256 identik
    stat_path = ROOT / "hasil" / "stat.json"
    pdf_path = ROOT / "hasil" / "laporan_20261217.pdf"
    run_jalankansh(awal, akhir)
    stat_sha_1 = sha256_file(stat_path)
    pdf_sha_1 = sha256_file(pdf_path)

    time.sleep(1.1)
    run_jalankansh(awal, akhir)
    stat_sha_2 = sha256_file(stat_path)
    pdf_sha_2 = sha256_file(pdf_path)

    assert stat_sha_1 == stat_sha_2, f"stat.json tidak deterministik! run1={stat_sha_1} vs run2={stat_sha_2}"
    cek_log_bersih(ROOT / "hasil" / "laporan_20261217.log")

    # 3. T-SEC-04: Pemindaian berkas terlacak & riwayat commit Git bebas kredensial
    ls_out = subprocess.check_output(["git", "ls-files"], cwd=str(ROOT), text=True, encoding="utf-8")
    tracked = [x.strip() for x in ls_out.splitlines() if x.strip()]
    forbidden_tracked = [
        f for f in tracked
        if f == ".env" or f == "broker/passwd" or f.endswith((".pem", ".key"))
    ]
    assert not forbidden_tracked, f"Berkas rahasia terlacak di Git: {forbidden_tracked}"

    secrets: list[str] = []
    if len(env.get("MQTT_PASS", "")) >= 4:
        secrets.append(env["MQTT_PASS"])
    parsed_db = urlparse(db_url)
    if parsed_db.password and len(parsed_db.password) >= 4:
        secrets.append(parsed_db.password)
    for pw in devs.values():
        if len(pw) >= 4:
            secrets.append(pw)
    secrets = sorted(set(secrets))

    leaks_files: list[str] = []
    pk_re = re.compile(r"-----BEGIN [A-Z ]*PRIVATE KEY-----")
    for rel in tracked:
        fp = ROOT / rel
        if not fp.is_file():
            continue
        txt = fp.read_text(encoding="utf-8", errors="ignore")
        if pk_re.search(txt) or any(sec in txt for sec in secrets):
            leaks_files.append(rel)
    assert not leaks_files, f"Temuan pola kredensial/kunci privat pada berkas terlacak: {leaks_files}"

    git_hist = subprocess.check_output(
        ["git", "log", "-p", "--all"],
        cwd=str(ROOT),
        text=True,
        encoding="utf-8",
        errors="ignore",
    )
    assert not pk_re.search(git_hist), "Private key ditemukan dalam riwayat commit Git!"
    assert not any(sec in git_hist for sec in secrets), "Nilai kredensial .env ditemukan dalam riwayat commit Git!"

    hasil_dir = ROOT / "hasil"
    rep_log = (
        f"LULUS T-REP-02 (Reproduktibilitas 2x Run Periode {awal}..{akhir}):\n"
        f"  run1 stat.json SHA-256 = {stat_sha_1}\n"
        f"  run2 stat.json SHA-256 = {stat_sha_2}\n"
        f"  identik_stat_json      = True\n"
        f"  run1 laporan PDF SHA-256 = {pdf_sha_1}\n"
        f"  run2 laporan PDF SHA-256 = {pdf_sha_2}\n"
    )
    (hasil_dir / "bukti_reproduktibilitas.log").write_text(rep_log, encoding="utf-8", newline="\n")

    sec_log = (
        "LULUS UJI KEAMANAN LAPORAN & REPO (T-SEC-01, T-SEC-02, T-SEC-04):\n"
        f"  T-SEC-01 (muatan karakter khusus LaTeX) : LULUS (0 error di laporan_20261217.log, PDF terbit)\n"
        f"  T-SEC-02 (anti shell-escape / write18)  : LULUS (berkas pwned_sec.txt tidak pernah tercipta)\n"
        f"  T-SEC-04 (scan {len(tracked)} berkas & git log -p) : LULUS (0 temuan kredensial/kunci privat)\n"
    )
    (hasil_dir / "bukti_keamanan_laporan.log").write_text(sec_log, encoding="utf-8", newline="\n")

    print(rep_log.rstrip())
    print(sec_log.rstrip())


if __name__ == "__main__":
    try:
        main()
    except Exception as exc:
        print(f"GAGAL UJI KEAMANAN/REPRODUKTIBILITAS: {exc}", file=sys.stderr)
        sys.exit(1)
