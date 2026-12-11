#!/usr/bin/env python3
"""Stub publisher 5A (mendukung kredensial per perangkat, state/online retained + LWT).
Kredensial dibaca dari variabel lingkungan (DEVICE_ID/DEVICE_PASS atau MQTT_USER/MQTT_PASS)."""
import datetime, json, os, sys, time
import paho.mqtt.client as mqtt

T = os.environ.get("TENANT", "uji")
D = os.environ.get("DEVICE_ID", "g00-b01")
FW = os.environ.get("FW_VERSION", "1.0.0")


def ts_now():
    return datetime.datetime.now(datetime.timezone.utc).strftime("%Y-%m-%dT%H:%M:%SZ")


def base(n, prefix="inf", topik_id=None):
    return {
        "schema_version": "1.0",
        "device_id": topik_id or D,
        "msg_id": f"{D}-{prefix}-{n:09d}",
        "ts": ts_now(),
        "ts_sync": True,
        "uptime_ms": n * 1000,
        "fw_version": FW,
        "mode": "replay",
        "synthetic": True,
    }


def state_payload(status, alasan, seq=1):
    m = base(seq, prefix=f"state-{alasan}")
    m.update(status=status, alasan=alasan, slot_aktif="A")
    return json.dumps(m)


def inf(n, prefix="inf"):
    m = base(n, prefix=prefix)
    m.update(
        model_id="P2-v1",
        model_sha256="0" * 64,
        tugas="klasifikasi",
        label="etanol",
        label_idx=0,
        skor=[1.0, 0.0, 0.0, 0.0, 0.0, 0.0],
        nilai=None,
        nilai_satuan=None,
        latensi_inferensi_us=100,
        sumber_cuplikan="stub",
    )
    return m


kasus = {
    "ok": lambda n: json.dumps(inf(n, "ok")),
    "duplikat": lambda n: json.dumps(inf(1, "ok")),
    "bukan_json": lambda n: "{rusak",
    "versi_salah": lambda n: json.dumps({**inf(n, "v2"), "schema_version": "9.9"}),
    "medan_hilang": lambda n: json.dumps({k: v for k, v in inf(n, "v3").items() if k != "msg_id"}),
    "tipe_salah": lambda n: json.dumps({**inf(n, "v4"), "ts_sync": "ya"}),
    "id_beda": lambda n: json.dumps({**inf(n, "v5"), "device_id": "orang-lain"}),
    "terlalu_besar": lambda n: json.dumps({**inf(n, "v6"), "sumber_cuplikan": "x" * 5000}),
    "injeksi": lambda n: json.dumps({**inf(n, "inj"), "label": "a&b\\textbf{x}\\input{/etc/passwd}"}),
}

if __name__ == "__main__":
    jenis = sys.argv[1] if len(sys.argv) > 1 else "ok"
    jml = int(sys.argv[2]) if len(sys.argv) > 2 else 5
    user = os.environ.get("DEVICE_USER") or os.environ.get("DEVICE_ID") or os.environ.get("MQTT_USER")
    pw = os.environ.get("DEVICE_PASS") or os.environ.get("MQTT_PASS", "")
    c = mqtt.Client(mqtt.CallbackAPIVersion.VERSION2, client_id=f"stub-{D}")
    if user:
        c.username_pw_set(user, pw)
    topik_state = f"iot5/{T}/{D}/state/online"
    c.will_set(topik_state, state_payload("offline", "will", int(time.time())), qos=1, retain=True)
    c.connect(os.environ.get("MQTT_HOST", "127.0.0.1"), int(os.environ.get("MQTT_PORT", "1884")), keepalive=15)
    c.loop_start()
    c.publish(topik_state, state_payload("online", "boot", int(time.time())), qos=1, retain=True).wait_for_publish()
    for n in range(1, jml + 1):
        c.publish(f"iot5/{T}/{D}/telemetry/inference", kasus[jenis](n), qos=1).wait_for_publish()
        time.sleep(0.1)
    if os.environ.get("SHUTDOWN_BERSIH", "1") == "1":
        c.publish(topik_state, state_payload("offline", "shutdown", int(time.time()) + 1), qos=1, retain=True).wait_for_publish()
    time.sleep(0.3)
    c.loop_stop()
    c.disconnect()
