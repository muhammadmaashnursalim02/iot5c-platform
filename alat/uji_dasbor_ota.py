import base64, hashlib, json, os, time, urllib.request
from pathlib import Path
import paho.mqtt.client as mqtt
from uji_acl_state_dedup import payload_state, payload_inf

def load_env(path=".env"):
    env = {}
    for ln in Path(path).read_text(encoding="utf-8").splitlines():
        ln = ln.strip()
        if not ln or ln.startswith("#") or "=" not in ln:
            continue
        k, v = ln.split("=", 1)
        env[k.strip()] = v.strip().strip('"').strip("'")
    return env

ENV = load_env()
BASE = f"http://127.0.0.1:{ENV.get('DASBOR_PORT', '3000')}"
MQTT_HOST = ENV.get("MQTT_HOST", "127.0.0.1")
MQTT_PORT = int(ENV.get("MQTT_PORT", "1884"))
TENANT = ENV.get("TENANT", "uji")

# Kredensial perangkat g00-b01 dari MQTT_DEVICES
devs = dict(item.split(":", 1) for item in ENV["MQTT_DEVICES"].split(","))
DEV = "g00-b01"
DEV_PASS = devs[DEV]

def http_json(path, payload=None):
    req = urllib.request.Request(
        BASE + path,
        data=json.dumps(payload).encode() if payload is not None else None,
        headers={"Content-Type": "application/json"} if payload is not None else {},
        method="POST" if payload is not None else "GET",
    )
    with urllib.request.urlopen(req, timeout=10) as resp:
        assert resp.status == 200
        return json.loads(resp.read().decode("utf-8"))

# 1. Verifikasi halaman web statis D1-D6
with urllib.request.urlopen(BASE + "/", timeout=10) as resp:
    html = resp.read().decode("utf-8")
    assert resp.status == 200
    for marker in ["D1", "D2", "D3", "D4", "D5", "D6", "synthetic=true"]:
        assert marker in html, f"Marker {marker} hilang di index.html"

# 2. Terbitkan 1 inferensi synthetic=false & 1 synthetic=true + 1 kejadian alarm via MQTT
cli = mqtt.Client(mqtt.CallbackAPIVersion.VERSION2, client_id=f"uji-dsh-{int(time.time())}")
cli.username_pw_set(DEV, DEV_PASS)

offer_box = []
chunks_box = {}
def on_msg(_c, _u, msg):
    data = json.loads(msg.payload.decode("utf-8"))
    if msg.topic.endswith("/ota/offer"):
        offer_box.append(data)
    elif msg.topic.endswith("/ota/chunk"):
        chunks_box[data["chunk_idx"]] = data

cli.on_message = on_msg
cli.connect(MQTT_HOST, MQTT_PORT, 30)
cli.subscribe(f"iot5/{TENANT}/{DEV}/ota/offer", qos=1)
cli.subscribe(f"iot5/{TENANT}/{DEV}/ota/chunk", qos=1)
cli.loop_start()
time.sleep(0.5)

now_s = int(time.time())
cli.publish(
    f"iot5/{TENANT}/{DEV}/state/online",
    payload_state(DEV, "online", "boot", f"dsh-{now_s}"),
    qos=1,
    retain=True,
).wait_for_publish()
for idx, is_syn in enumerate([False, True]):
    inf = {
        "schema_version": "1.0",
        "device_id": DEV,
        "msg_id": f"inf-dsh-{now_s}-{idx}",
        "ts": time.strftime("%Y-%m-%dT%H:%M:%SZ", time.gmtime(now_s + idx)), "ts_sync": True,
        "uptime_ms": 10000 + idx * 500,
        "fw_version": "1.2.3",
        "mode": "uji" if is_syn else "inferensi",
        "synthetic": is_syn,
        "di_luar_rentang": False,
        "model_id": "kopi_svm_v1",
        "tugas": "klasifikasi",
        "label": "arabika_grade_a",
        "skor": [0.91, 0.09],
        "latensi_inferensi_us": 420 + idx * 15,
    }
    cli.publish(f"iot5/{TENANT}/{DEV}/telemetry/inference", json.dumps(inf), qos=1)

evt = {
    "schema_version": "1.0",
    "device_id": DEV,
    "msg_id": f"evt-dsh-{now_s}",
    "ts": time.strftime("%Y-%m-%dT%H:%M:%SZ", time.gmtime(now_s)),
    "ts_sync": True,
    "uptime_ms": 10800,
    "fw_version": "1.2.3",
    "mode": "live",
    "synthetic": False,
    "jenis": "suhu_tinggi",
    "tingkat": "peringatan",
    "pesan": "Suhu ruang sensor 42.5C",
}
cli.publish(f"iot5/{TENANT}/{DEV}/event/alarm", json.dumps(evt), qos=1)
time.sleep(1.0)

# 3. Verifikasi D1, D2, D3, D5, D6 dari API
cli.publish(f"iot5/{TENANT}/{DEV}/telemetry/inference", payload_inf(DEV, 1, "dsh-syn"), qos=1)
real_inf = json.loads(payload_inf(DEV, 2, "dsh-real"))
real_inf["synthetic"] = False
cli.publish(f"iot5/{TENANT}/{DEV}/telemetry/inference", json.dumps(real_inf), qos=1)
time.sleep(1.0)
ring = http_json("/api/ringkasan?include_synthetic=true")
assert len(ring["perangkat"]) >= 3, "Harus ada >=3 perangkat untuk 3 keadaan"
states = {p["device_id"]: p["keadaan"] for p in ring["perangkat"]}
assert "online" in states.values(), f"Keadaan online tidak ada: {states}"
assert ring["penghitung"]["total"]["diterima"] > 0
assert len(ring["kejadian"]) >= 1

inf_all = http_json(f"/api/inferensi?device_id={DEV}&rentang=1h&include_synthetic=true")
inf_real = http_json(f"/api/inferensi?device_id={DEV}&rentang=1h&include_synthetic=false")
assert inf_all["count"] > inf_real["count"], "Filter synthetic=false harus menyaring data uji"

# 4. Uji Server OTA MQTT (T-OTA-01..07 & D4)
bin_data = b"ESP32_FIRMWARE_TEST_5C_" * 140  # ~3220 byte -> 4 potongan @ 1024 B
sha_exp = hashlib.sha256(bin_data).hexdigest()
up = http_json("/api/ota/unggah", {
    "versi": "1.3.0-uji",
    "catatan": "Uji E2E OTA MQTT",
    "data_b64": base64.b64encode(bin_data).decode("ascii"),
})
assert up["ok"] and up["sha256"] == sha_exp

kamp = http_json("/api/ota/kampanye", {
    "versi": "1.3.0-uji",
    "device_ids": [DEV],
    "ukuran_potongan": 1024,
    "jeda_ms": 20,
})
assert kamp["ok"] and kamp["jumlah_potongan"] == 4

# Tunggu offer & 4 chunk diterima via MQTT
deadline = time.time() + 10
while time.time() < deadline and (not offer_box or len(chunks_box) < 4):
    time.sleep(0.1)

assert len(offer_box) >= 1, "ota/offer tidak diterima perangkat"
assert len(chunks_box) == 4, f"Hanya menerima {len(chunks_box)}/4 potongan"

# Simulasikan ack & transisi status perangkat
def ota_payload(state, msg_id):
    return json.dumps({"schema_version": "1.0", "device_id": DEV, "msg_id": msg_id, "ts": time.strftime("%Y-%m-%dT%H:%M:%SZ", time.gmtime()), "ts_sync": True, "uptime_ms": 12000, "fw_version": "1.2.3", "mode": "live", "synthetic": False, "state": state})
cli.publish(f"iot5/{TENANT}/{DEV}/ota/status", ota_payload("DOWNLOADING", "ota-dl"), qos=1)
for idx in range(4):
    cli.publish(f"iot5/{TENANT}/{DEV}/ota/ack", json.dumps({"schema_version":"1.0", "device_id":DEV, "msg_id":f"ota-ack-{idx}", "ts":time.strftime("%Y-%m-%dT%H:%M:%SZ", time.gmtime()), "ts_sync":True, "uptime_ms":12000, "fw_version":"1.2.3", "mode":"live", "synthetic":False, "chunk_idx":idx}), qos=1)
cli.publish(f"iot5/{TENANT}/{DEV}/ota/status", ota_payload("VERIFYING", "ota-vfy"), qos=1)
cli.publish(f"iot5/{TENANT}/{DEV}/ota/status", ota_payload("CONFIRMED", "ota-ok"), qos=1)
time.sleep(2.0)

ring_ota = http_json("/api/ringkasan?include_synthetic=true")
ota_b01 = [o for o in ring_ota["ota_perangkat"] if o["kampanye_id"] == kamp["kampanye_id"] and o["device_id"] == DEV]
assert ota_b01, "Status kampanye OTA tidak muncul di /api/ringkasan"
assert ota_b01[0]["keadaan"] == "CONFIRMED", f"Keadaan OTA salah: {ota_b01[0]}"
assert ota_b01[0]["potongan_diterima"] == 4, f"Potongan salah: {ota_b01[0]}"

cli.loop_stop()
cli.disconnect()

print("LULUS E2E DASBOR D1-D6 & SERVER OTA MQTT:")
print(f"  perangkat={len(ring_ota['perangkat'])}, states={states}")
print(f"  inferensi all={inf_all['count']} vs non-synthetic={inf_real['count']}")
print(f"  penghitung total={ring_ota['penghitung']['total']}")
print(f"  ota kampanye #{kamp['kampanye_id']} keadaan={ota_b01[0]['keadaan']} potongan={ota_b01[0]['potongan_diterima']}/{ota_b01[0]['jumlah_potongan']}")
