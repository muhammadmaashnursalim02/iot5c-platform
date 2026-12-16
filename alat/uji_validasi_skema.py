#!/usr/bin/env python3
"""Uji validasi skema deklaratif T-ING-01..05 + validasi ts RFC3339 & ota/ack Lampiran B.
Menerbitkan 7 kasus penolakan ke Mosquitto sebagai g00-b01, memverifikasi ketujuh alasan
di tabel surat_mati, dan mengekspor bukti ke hasil/surat_mati_contoh.csv."""

import csv
import json
import subprocess
import sys
import time
from pathlib import Path
import paho.mqtt.client as mqtt

ROOT = Path(__file__).resolve().parent.parent
PSQL = r"C:\Program Files\PostgreSQL\16\bin\psql.exe"


def load_env():
    d = {}
    for line in (ROOT / ".env").read_text(encoding="utf-8").splitlines():
        s = line.strip()
        if s and not s.startswith("#") and "=" in s:
            k, v = s.split("=", 1)
            d[k.strip()] = v.strip().strip("\"'")
    return d


def psql_rows(db_url: str, query: str) -> list[list[str]]:
    r = subprocess.run(
        [PSQL, "-d", db_url, "-At", "-F", "\t", "-c", query],
        capture_output=True,
        text=True,
        encoding="utf-8",
        check=False,
    )
    if r.returncode != 0:
        raise RuntimeError(f"psql gagal: {r.stderr.strip()}")
    rows = []
    for line in r.stdout.splitlines():
        if line.strip():
            rows.append(line.split("\t"))
    return rows


def main():
    env = load_env()
    db_url = env["DATABASE_URL"]
    host = env.get("MQTT_HOST", "127.0.0.1")
    port = int(env.get("MQTT_PORT", "1884"))
    tenant = env.get("TENANT", "uji")
    devs = dict(x.split(":", 1) for x in env["MQTT_DEVICES"].split(",") if ":" in x)
    dev = "g00-b01"
    dev_pass = devs[dev]

    start_ts = psql_rows(db_url, "SELECT to_char(now() AT TIME ZONE 'UTC', 'YYYY-MM-DD\"T\"HH24:MI:SS.US\"Z\"');")[0][0]
    run_tag = str(time.time_ns() // 1_000_000)
    ts_ok = time.strftime("%Y-%m-%dT%H:%M:%SZ", time.gmtime())

    def base_inf(suffix):
        return {
            "schema_version": "1.0",
            "device_id": dev,
            "msg_id": f"val-{run_tag}-{suffix}",
            "ts": ts_ok,
            "ts_sync": True,
            "uptime_ms": 1000,
            "fw_version": "1.2.3",
            "mode": "replay",
            "synthetic": True,
            "model_id": "P2-v1",
            "tugas": "klasifikasi",
            "latensi_inferensi_us": 100,
        }

    kasus = [
        # T-ING-01: Bukan JSON
        (f"iot5/{tenant}/{dev}/telemetry/raw", b"{rusak_json_validasi_" + run_tag.encode("ascii")),
        # T-ING-02: Versi skema tidak dikenal
        (f"iot5/{tenant}/{dev}/telemetry/inference", json.dumps({**base_inf("v2"), "schema_version": "9.9"}).encode()),
        # T-ING-03: Medan wajib hilang (msg_id)
        (f"iot5/{tenant}/{dev}/telemetry/inference", json.dumps({k: v for k, v in base_inf("v3").items() if k != "msg_id"}).encode()),
        # T-ING-04: device_id muatan berbeda dari topik
        (f"iot5/{tenant}/{dev}/telemetry/inference", json.dumps({**base_inf("v5"), "device_id": "g00-b99"}).encode()),
        # T-ING-05: Muatan melampaui 4096 byte
        (f"iot5/{tenant}/{dev}/telemetry/raw", json.dumps({
            **base_inf("v6"),
            "kanal": ["s0"],
            "nilai_adc": [100],
            "nilai_satuan": "LSB",
            "catatan": "X" * 4500,
        }).encode()),
        # Validasi baru: ts bukan RFC3339
        (f"iot5/{tenant}/{dev}/telemetry/inference", json.dumps({**base_inf("ts"), "ts": "bukan-tanggal"}).encode()),
        # Validasi baru: ota/ack tanpa campaign_id
        (f"iot5/{tenant}/{dev}/ota/ack", json.dumps({
            "schema_version": "1.0",
            "device_id": dev,
            "msg_id": f"val-{run_tag}-ack",
            "ts": ts_ok,
            "ts_sync": True,
            "uptime_ms": 1010,
            "fw_version": "1.2.3",
            "mode": "live",
            "synthetic": True,
            "seq": 0,
            "diterima": True,
            "chunk_hash_cocok": True,
        }).encode()),
    ]

    cli = mqtt.Client(mqtt.CallbackAPIVersion.VERSION2, client_id=f"uji-valid-{run_tag}")
    cli.username_pw_set(dev, dev_pass)
    cli.connect(host, port, 30)
    cli.loop_start()
    for topik, payload in kasus:
        cli.publish(topik, payload, qos=1).wait_for_publish()
    cli.loop_stop()
    cli.disconnect()

    time.sleep(2.0)

    rows = psql_rows(
        db_url,
        f"""
        SELECT
          id,
          to_char(waktu_terima AT TIME ZONE 'UTC', 'YYYY-MM-DD"T"HH24:MI:SS"Z"'),
          topik,
          alasan,
          COALESCE(versi_skema, ''),
          replace(replace(replace(left(encode(substring(muatan from 1 for 480), 'escape'), 200), E'\\r', ' '), E'\\n', ' '), E'\\t', ' ')
        FROM surat_mati
        WHERE waktu_terima >= '{start_ts}'::timestamptz
        ORDER BY id ASC;
        """,
    )

    alasan_ada = {r[3] for r in rows}
    wajib = {
        "json_tidak_sah",
        "versi_tidak_dikenal",
        "medan_hilang:msg_id",
        "id_tidak_cocok",
        "terlalu_besar",
        "tipe_salah:ts",
        "medan_hilang:campaign_id",
    }
    kurang = sorted(wajib - alasan_ada)
    assert not kurang, f"Alasan penolakan belum ditemukan di surat_mati: {kurang}; ditemukan: {sorted(alasan_ada)}"

    out_csv = ROOT / "hasil" / "surat_mati_contoh.csv"
    out_csv.parent.mkdir(exist_ok=True)
    with out_csv.open("w", encoding="utf-8", newline="") as f:
        w = csv.writer(f)
        w.writerow(["id", "waktu_terima", "topik", "alasan", "versi_skema", "cuplikan_muatan"])
        for r in rows:
            w.writerow(r)

    print(f"LULUS UJI VALIDASI SKEMA ({len(rows)} baris surat_mati dicatat):")
    for a in sorted(wajib):
        print(f"  - {a}: TERBUKTI")
    print(f"Diekspor ke -> {out_csv}")


if __name__ == "__main__":
    try:
        main()
    except Exception as exc:
        print(f"GAGAL UJI VALIDASI SKEMA: {exc}", file=sys.stderr)
        sys.exit(1)
