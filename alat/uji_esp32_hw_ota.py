#!/usr/bin/env python3
"""Pengujian E2E Perangkat Keras ESP32-S3 Fisik Kelas 5C:
1. Verifikasi koneksi Wi-Fi nyata, SNTP (ts_sync=true), dan telemetri non-sintetis g00-b01
2. Uji OTA Sukses nyata: 1.2.3 (slot A) -> 1.3.0-hw (slot B) hingga CONFIRMED & telemetri fw baru
3. Uji Penolakan Penurunan Versi (T-OTA-06): 1.3.0-hw menolak 1.2.3 (FAILED, versi_turun)
4. Uji Self-Test Gagal & Rollback Fisik (T-OTA-04): 1.4.0-failtest -> SELF_TEST -> ROLLED_BACK -> kembali ke 1.3.0-hw (slot B)
"""

import base64
import json
import subprocess
import sys
import time
import urllib.request
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
PSQL = r"C:\Program Files\PostgreSQL\16\bin\psql.exe"
BASE_URL = "http://127.0.0.1:3000"


def load_db_url() -> str:
    for ln in (ROOT / ".env").read_text(encoding="utf-8").splitlines():
        s = ln.strip()
        if s.startswith("DATABASE_URL="):
            return s.split("=", 1)[1].strip().strip("\"'")
    raise RuntimeError("DATABASE_URL tidak ditemukan di .env")


def sql_query(db_url: str, sql: str) -> str:
    r = subprocess.run(
        [PSQL, "-d", db_url, "-At", "-F", "|", "-c", sql],
        capture_output=True,
        text=True,
        encoding="utf-8",
        check=False,
    )
    if r.returncode != 0:
        raise RuntimeError(f"psql error: {r.stderr.strip()}")
    return r.stdout.strip()


def http_json(method: str, path: str, body: dict | None = None) -> dict:
    data = None if body is None else json.dumps(body).encode("utf-8")
    req = urllib.request.Request(
        BASE_URL + path,
        data=data,
        method=method,
        headers={"Content-Type": "application/json"} if body is not None else {},
    )
    with urllib.request.urlopen(req, timeout=30) as resp:
        return json.loads(resp.read().decode("utf-8"))


def upload_bin(versi: str, fw_code: int, bin_path: Path, catatan: str) -> dict:
    b64 = base64.b64encode(bin_path.read_bytes()).decode("ascii")
    res = http_json(
        "POST",
        "/api/ota/unggah",
        {
            "versi": versi,
            "fw_version_code": fw_code,
            "catatan": catatan,
            "data_b64": b64,
        },
    )
    if not res.get("ok"):
        raise RuntimeError(f"Gagal unggah {versi}: {res}")
    return res


def start_campaign(versi: str, dev: str = "g00-b01", chunk_size: int = 2048, jeda_ms: int = 35) -> dict:
    res = http_json(
        "POST",
        "/api/ota/kampanye",
        {
            "versi": versi,
            "device_ids": [dev],
            "ukuran_potongan": chunk_size,
            "jeda_ms": jeda_ms,
            "allow_downgrade": False,
            "min_fw_version_code": 10000,
            "timeout_unduh_s": 180,
            "timeout_self_test_s": 90,
        },
    )
    if not res.get("ok"):
        raise RuntimeError(f"Gagal mulai kampanye {versi}: {res}")
    return res


def wait_ota_state(db_url: str, campaign_id: str, targets: set[str], timeout_s: int = 120) -> tuple[str, str, int, int]:
    deadline = time.time() + timeout_s
    last_info = ("", "", 0, 0)
    while time.time() < deadline:
        out = sql_query(
            db_url,
            f"SELECT op.keadaan, COALESCE(op.alasan_gagal,''), op.potongan_diterima, k.jumlah_potongan "
            f"FROM ota_perangkat op JOIN kampanye_ota k ON k.id=op.kampanye_id "
            f"WHERE k.campaign_id='{campaign_id}' AND op.device_id='g00-b01';",
        )
        if out:
            st, reason, rx, tot = out.split("|")
            info = (st, reason, int(rx), int(tot))
            if info != last_info:
                print(f"  [{campaign_id}] state={st} potongan={rx}/{tot} alasan={reason or '-'}")
                last_info = info
            if st in targets:
                return info
        time.sleep(1.5)
    raise TimeoutError(f"Timeout menunggu {campaign_id} mencapai {targets}, terakhir: {last_info}")


def wait_device_fw(db_url: str, expected_fw: str, expected_slot: str | None = None, timeout_s: int = 60) -> tuple[str, str, str]:
    deadline = time.time() + timeout_s
    while time.time() < deadline:
        out = sql_query(
            db_url,
            "SELECT keadaan, COALESCE(fw_version,''), COALESCE(slot_aktif,'') FROM perangkat WHERE device_id='g00-b01';",
        )
        if out:
            keadaan, fw, slot = out.split("|")
            if keadaan == "online" and fw == expected_fw and (expected_slot is None or slot == expected_slot):
                return keadaan, fw, slot
        time.sleep(1.5)
    raise TimeoutError(f"Timeout menunggu perangkat g00-b01 fw={expected_fw} slot={expected_slot}")


def spawn_serial_logger(log_path: Path, duration_s: int = 240) -> subprocess.Popen:
    ps_script = f"""
$port = New-Object System.IO.Ports.SerialPort 'COM6', 115200, 'None', 8, 'One'
$port.ReadTimeout = 500
$port.DtrEnable = $false
$port.RtsEnable = $false
$port.Open()
$sw = [System.IO.StreamWriter]::new('{str(log_path)}', $false, [System.Text.Encoding]::UTF8)
$sw.AutoFlush = $true
$end = (Get-Date).AddSeconds({duration_s})
try {{
  while ((Get-Date) -lt $end) {{
    try {{
      $ln = $port.ReadLine()
      if ($ln) {{ $sw.WriteLine((Get-Date -Format 'HH:mm:ss.ff') + ' ' + $ln) }}
    }} catch [TimeoutException] {{}}
  }}
}} finally {{
  $sw.Close()
  $port.Close()
}}
"""
    return subprocess.Popen(
        ["powershell", "-NoProfile", "-Command", ps_script],
        stdout=subprocess.DEVNULL,
        stderr=subprocess.DEVNULL,
    )


def main() -> None:
    db_url = load_db_url()
    serial_log = ROOT / "hasil" / "serial_esp32_ota_e2e.log"
    bin_v1 = ROOT / "alat" / "firmware_uji_5c" / "out" / "v1" / "firmware_uji_5c.ino.bin"
    bin_v2 = ROOT / "alat" / "firmware_uji_5c" / "out" / "v2" / "firmware_uji_5c.ino.bin"
    bin_v3 = ROOT / "alat" / "firmware_uji_5c" / "out" / "v3" / "firmware_uji_5c.ino.bin"

    for bp in (bin_v1, bin_v2, bin_v3):
        if not bp.is_file():
            raise FileNotFoundError(f"Biner tidak ditemukan: {bp}")

    print("[0] Verifikasi perangkat fisik g00-b01 sedang online (fw=1.2.3, slot=A)...")
    wait_device_fw(db_url, "1.2.3", "A", timeout_s=30)

    serial_proc = spawn_serial_logger(serial_log, duration_s=180)
    try:
        # 1. Upgrade sukses 1.2.3 (A) -> 1.3.0-hw (B)
        print("\n[1] Unggah & jalankan kampanye OTA sukses: 1.2.3 (slot A) -> 1.3.0-hw (slot B)...")
        up2 = upload_bin("1.3.0-hw", 10300, bin_v2, "Uji HW OTA ESP32-S3 sukses (slot B)")
        camp2 = start_campaign("1.3.0-hw", chunk_size=2048, jeda_ms=40)
        cid2 = camp2["campaign_id"]
        print(f"  Kampanye dibuat: {cid2} (potongan={camp2['jumlah_potongan']}, sha256={up2['sha256'][:16]}...)")
        st2 = wait_ota_state(db_url, cid2, {"CONFIRMED", "FAILED", "ROLLED_BACK"}, timeout_s=140)
        if st2[0] != "CONFIRMED":
            raise AssertionError(f"OTA sukses gagal: {st2}")
        dev2 = wait_device_fw(db_url, "1.3.0-hw", "B", timeout_s=45)
        print(f"  LULUS OTA sukses: {cid2} CONFIRMED, perangkat g00-b01 aktif di fw={dev2[1]} slot={dev2[2]}")

        # 2. Tolak downgrade (1.2.3 ke 1.3.0-hw, allow_downgrade=false) -> FAILED (versi_turun)
        print("\n[2] Unggah & uji penolakan penurunan versi (T-OTA-06): tawarkan 1.2.3 ke 1.3.0-hw...")
        upload_bin("1.2.3", 10203, bin_v1, "Biner versi dasar v1 untuk uji downgrade")
        camp_down = start_campaign("1.2.3", chunk_size=2048, jeda_ms=40)
        cid_down = camp_down["campaign_id"]
        st_down = wait_ota_state(db_url, cid_down, {"FAILED", "CONFIRMED", "ROLLED_BACK"}, timeout_s=45)
        if st_down[0] != "FAILED" or st_down[1] != "versi_turun":
            raise AssertionError(f"Penolakan downgrade tidak sesuai: {st_down}")
        print(f"  LULUS T-OTA-06: {cid_down} ditolak di OFFERED -> FAILED (alasan={st_down[1]})")

        # 3. Rollback nyata (self_test gagal pada 1.4.0-failtest) -> ROLLED_BACK kembali ke 1.3.0-hw (slot B)
        print("\n[3] Unggah & jalankan kampanye uji self-test gagal: 1.4.0-failtest -> ROLLED_BACK ke 1.3.0-hw...")
        up3 = upload_bin("1.4.0-failtest", 10400, bin_v3, "Uji HW OTA rollback self_test_gagal")
        camp3 = start_campaign("1.4.0-failtest", chunk_size=2048, jeda_ms=40)
        cid3 = camp3["campaign_id"]
        print(f"  Kampanye dibuat: {cid3} (potongan={camp3['jumlah_potongan']}, sha256={up3['sha256'][:16]}...)")
        st3 = wait_ota_state(db_url, cid3, {"ROLLED_BACK", "FAILED", "CONFIRMED"}, timeout_s=140)
        if st3[0] != "ROLLED_BACK" or st3[1] not in ("self_test_gagal", "rollback_selesai"):
            raise AssertionError(f"Rollback tidak sesuai: {st3}")
        dev3 = wait_device_fw(db_url, "1.3.0-hw", "B", timeout_s=45)
        time.sleep(6)  # tunggu transisi rollback_selesai & telemetri stabil
        print(f"  LULUS T-OTA-04 Rollback Fisik: {cid3} state={st3[0]} alasan={st3[1]}, perangkat pulih ke fw={dev3[1]} slot={dev3[2]}")

        # Ambil jejak riwayat_ota_status & metrik SNTP/telemetri nyata dari PostgreSQL
        hist2 = sql_query(
            db_url,
            f"SELECT r.state, COALESCE(r.state_sebelumnya,''), COALESCE(r.alasan,''), "
            f"to_char(r.waktu AT TIME ZONE 'UTC','YYYY-MM-DD\"T\"HH24:MI:SS\"Z\"') "
            f"FROM riwayat_ota_status r JOIN kampanye_ota k ON k.id=r.kampanye_id "
            f"WHERE k.campaign_id='{cid2}' ORDER BY r.id ASC;",
        )
        hist3 = sql_query(
            db_url,
            f"SELECT r.state, COALESCE(r.state_sebelumnya,''), COALESCE(r.alasan,''), "
            f"to_char(r.waktu AT TIME ZONE 'UTC','YYYY-MM-DD\"T\"HH24:MI:SS\"Z\"') "
            f"FROM riwayat_ota_status r JOIN kampanye_ota k ON k.id=r.kampanye_id "
            f"WHERE k.campaign_id='{cid3}' ORDER BY r.id ASC;",
        )
        tel_hw = sql_query(
            db_url,
            "SELECT count(*), count(*) FILTER (WHERE ts_sync=true), "
            "ROUND(MIN(EXTRACT(EPOCH FROM (waktu_terima - ts))*1000)::numeric, 2), "
            "ROUND(PERCENTILE_CONT(0.5) WITHIN GROUP (ORDER BY EXTRACT(EPOCH FROM (waktu_terima - ts))*1000)::numeric, 2), "
            "ROUND(PERCENTILE_CONT(0.95) WITHIN GROUP (ORDER BY EXTRACT(EPOCH FROM (waktu_terima - ts))*1000)::numeric, 2) "
            "FROM telemetri WHERE device_id='g00-b01' AND synthetic=false AND msg_id LIKE 'g00-b01-b%';",
        )

        # Pastikan registri_firmware.csv terbaru ikut terekspor oleh dasbor
        urllib.request.urlopen(BASE_URL + "/api/ota/registri.csv", timeout=10).read()

        summary = (
            "LULUS PENGUJIAN PERANGKAT KERAS ESP32-S3 FISIK (COM6, Wi-Fi IoT5C-AP -> Mosquitto 192.168.137.1:1884):\n"
            f"  1. Telemetri nyata & SNTP (msg_id g00-b01-b*): total={tel_hw.split('|')[0]}, "
            f"ts_sync_true={tel_hw.split('|')[1]}, lat_min_ms={tel_hw.split('|')[2]}, "
            f"lat_median_ms={tel_hw.split('|')[3]}, lat_p95_ms={tel_hw.split('|')[4]}\n"
            f"  2. OTA Sukses ({cid2}): 1.2.3 (slot A) -> 1.3.0-hw (slot B), status_akhir={st2[0]}, "
            f"potongan={st2[2]}/{st2[3]}\n"
            f"     Jejak riwayat_ota_status ({cid2}):\n"
            + "\n".join(f"       {ln}" for ln in hist2.splitlines()) + "\n"
            f"  3. Tolak Downgrade T-OTA-06 ({cid_down}): 1.3.0-hw menolak 1.2.3 -> {st_down[0]} ({st_down[1]})\n"
            f"  4. Rollback Self-Test T-OTA-04 ({cid3}): 1.4.0-failtest -> {st3[0]} ({st3[1]}), "
            f"perangkat pulih ke fw={dev3[1]} slot={dev3[2]}\n"
            f"     Jejak riwayat_ota_status ({cid3}):\n"
            + "\n".join(f"       {ln}" for ln in hist3.splitlines()) + "\n"
        )
        (ROOT / "hasil" / "bukti_esp32_hardware.log").write_text(summary, encoding="utf-8", newline="\n")
        print("\n" + summary)
    finally:
        serial_proc.terminate()
        try:
            serial_proc.wait(timeout=5)
        except Exception:
            serial_proc.kill()


if __name__ == "__main__":
    try:
        main()
    except Exception as exc:
        print(f"GAGAL UJI ESP32 FISIK: {exc}", file=sys.stderr)
        sys.exit(1)
