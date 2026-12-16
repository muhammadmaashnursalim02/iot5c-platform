import base64, hashlib, json, time, urllib.request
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


def http_text(path):
    with urllib.request.urlopen(BASE + path, timeout=10) as resp:
        assert resp.status == 200
        return resp.read().decode("utf-8")


run_tag = str(time.time_ns() // 1_000_000)

# 1. Verifikasi halaman web statis D1-D6
html = http_text("/")
for marker in ["D1", "D2", "D3", "D4", "D5", "D6", "synthetic=true"]:
    assert marker in html, f"Marker {marker} hilang di index.html"

# 2. Terbitkan inferensi klasifikasi, inferensi regresi, & kejadian alarm via MQTT
cli = mqtt.Client(mqtt.CallbackAPIVersion.VERSION2, client_id=f"uji-dsh-{run_tag}")
cli.username_pw_set(DEV, DEV_PASS)

offer_box = []
chunks_box = {}


def on_msg(_c, _u, msg):
    data = json.loads(msg.payload.decode("utf-8"))
    if msg.topic.endswith("/ota/offer"):
        offer_box.append(data)
    elif msg.topic.endswith("/ota/chunk"):
        chunks_box[data["seq"]] = data


cli.on_message = on_msg
cli.connect(MQTT_HOST, MQTT_PORT, 30)
cli.subscribe(f"iot5/{TENANT}/{DEV}/ota/offer", qos=1)
cli.subscribe(f"iot5/{TENANT}/{DEV}/ota/chunk", qos=1)
cli.loop_start()
time.sleep(0.5)

now_s = int(time.time())
cli.publish(
    f"iot5/{TENANT}/{DEV}/state/online",
    payload_state(DEV, "online", "boot", f"dsh-{run_tag}"),
    qos=1,
    retain=True,
).wait_for_publish()

for idx, is_syn in enumerate([False, True]):
    inf = {
        "schema_version": "1.0",
        "device_id": DEV,
        "msg_id": f"inf-dsh-{run_tag}-{idx}",
        "ts": time.strftime("%Y-%m-%dT%H:%M:%SZ", time.gmtime(now_s + idx)),
        "ts_sync": True,
        "uptime_ms": 10000 + idx * 500,
        "fw_version": "1.2.3",
        "mode": "replay" if is_syn else "live",
        "synthetic": is_syn,
        "model_id": "kopi_svm_v1",
        "tugas": "klasifikasi",
        "label": "arabika_grade_a",
        "skor": [0.91, 0.09],
        "latensi_inferensi_us": 420 + idx * 15,
    }
    cli.publish(f"iot5/{TENANT}/{DEV}/telemetry/inference", json.dumps(inf), qos=1).wait_for_publish()

reg_msg_id = f"inf-reg-{run_tag}"
reg_inf = {
    "schema_version": "1.0",
    "device_id": DEV,
    "msg_id": reg_msg_id,
    "ts": time.strftime("%Y-%m-%dT%H:%M:%SZ", time.gmtime(now_s + 2)),
    "ts_sync": True,
    "uptime_ms": 11200,
    "fw_version": "1.2.3",
    "mode": "live",
    "synthetic": False,
    "model_id": "gas_reg_v1",
    "tugas": "regresi",
    "nilai": 12.5,
    "nilai_satuan": "ppm",
    "latensi_inferensi_us": 390,
}
cli.publish(f"iot5/{TENANT}/{DEV}/telemetry/inference", json.dumps(reg_inf), qos=1).wait_for_publish()

evt = {
    "schema_version": "1.0",
    "device_id": DEV,
    "msg_id": f"evt-dsh-{run_tag}",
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
cli.publish(f"iot5/{TENANT}/{DEV}/event/alarm", json.dumps(evt), qos=1).wait_for_publish()

cli.publish(f"iot5/{TENANT}/{DEV}/telemetry/inference", payload_inf(DEV, 1, f"dsh-syn-{run_tag}"), qos=1).wait_for_publish()
real_inf = json.loads(payload_inf(DEV, 2, f"dsh-real-{run_tag}"))
real_inf["synthetic"] = False
cli.publish(f"iot5/{TENANT}/{DEV}/telemetry/inference", json.dumps(real_inf), qos=1).wait_for_publish()
time.sleep(1.5)

# 3. Verifikasi D1, D2, D3, D5, D6 dari API
ring = http_json("/api/ringkasan?include_synthetic=true")
assert len(ring["perangkat"]) >= 3, "Harus ada >=3 perangkat untuk 3 keadaan"
states = {p["device_id"]: p["keadaan"] for p in ring["perangkat"]}
assert "online" in states.values(), f"Keadaan online tidak ada: {states}"
assert ring["penghitung"]["total"]["diterima"] > 0
assert "laju" in ring and "jam_ini" in ring["laju"] and "rata_per_jam_24j" in ring["laju"], "Field laju D5 hilang"
assert "laju_per_jam" in ring and isinstance(ring["laju_per_jam"], list), "Field laju_per_jam D5 hilang"

alarm_uji = [k for k in ring["kejadian"] if k["msg_id"] == f"evt-dsh-{run_tag}"]
assert alarm_uji and alarm_uji[0]["aktif"] is True, f"Alarm uji harus aktif=true: {alarm_uji}"

inf_all = http_json(f"/api/inferensi?device_id={DEV}&rentang=1h&include_synthetic=true")
inf_real = http_json(f"/api/inferensi?device_id={DEV}&rentang=1h&include_synthetic=false")
assert inf_all["count"] > inf_real["count"], "Filter synthetic=false harus menyaring data uji"
reg_rows = [r for r in inf_real["rows"] if r["msg_id"] == reg_msg_id]
assert reg_rows and abs(reg_rows[0]["nilai"] - 12.5) < 1e-6 and reg_rows[0]["nilai_satuan"] == "ppm", (
    f"Inferensi regresi tidak terbaca benar: {reg_rows}"
)

# 4. Uji Server OTA MQTT sesuai Lampiran B
bin_data = b"ESP32_FIRMWARE_TEST_5C_" * 140  # ~3220 byte -> 4 potongan @ 1024 B
sha_exp = hashlib.sha256(bin_data).hexdigest()
up = http_json("/api/ota/unggah", {
    "versi": "1.3.0-uji",
    "catatan": "Uji E2E OTA MQTT",
    "data_b64": base64.b64encode(bin_data).decode("ascii"),
})
assert up["ok"] and up["sha256"] == sha_exp and up["fw_version_code"] == 10300, f"Upload galat: {up}"

kamp = http_json("/api/ota/kampanye", {
    "versi": "1.3.0-uji",
    "device_ids": [DEV],
    "ukuran_potongan": 1024,
    "jeda_ms": 20,
})
assert kamp["ok"] and kamp["jumlah_potongan"] == 4 and kamp["campaign_id"].startswith("ota-"), f"Kampanye galat: {kamp}"
cid = kamp["campaign_id"]

deadline = time.time() + 10
while time.time() < deadline and (not offer_box or len(chunks_box) < 4):
    time.sleep(0.1)

assert len(offer_box) >= 1, "ota/offer tidak diterima perangkat"
manifes = offer_box[-1]
kunci_b1 = [
    "schema_version", "campaign_id", "device_id", "ts",
    "fw_version", "fw_version_code", "fw_sha256", "fw_size_byte",
    "chunk_size_byte", "chunk_count", "chunk_encoding",
    "min_fw_version_code", "allow_downgrade", "timeout_unduh_s", "timeout_self_test_s", "catatan",
]
for k in kunci_b1:
    assert k in manifes, f"Kunci Listing B.1 hilang di manifes: {k}"
assert manifes["campaign_id"] == cid
assert manifes["fw_version_code"] == 10300
assert manifes["fw_sha256"] == sha_exp
assert manifes["fw_size_byte"] == len(bin_data)
assert manifes["chunk_size_byte"] == 1024
assert manifes["chunk_count"] == 4
assert manifes["chunk_encoding"] == "base64"

assert len(chunks_box) == 4, f"Hanya menerima {len(chunks_box)}/4 potongan"
rekonstruksi = bytearray()
for seq in range(4):
    c = chunks_box[seq]
    for k in ["schema_version", "campaign_id", "device_id", "seq", "total", "data", "chunk_sha256"]:
        assert k in c, f"Kunci Listing B.2 hilang di chunk {seq}: {k}"
    assert c["campaign_id"] == cid and c["device_id"] == DEV and c["total"] == 4
    pot = base64.b64decode(c["data"])
    assert hashlib.sha256(pot).hexdigest() == c["chunk_sha256"], f"chunk_sha256 tidak cocok di seq={seq}"
    rekonstruksi.extend(pot)
assert hashlib.sha256(bytes(rekonstruksi)).hexdigest() == manifes["fw_sha256"] == sha_exp

# Simulasikan ack acak + duplikat & seluruh transisi status OTA hingga CONFIRMED
def ota_payload(state, prev, msg_id):
    return json.dumps({
        "schema_version": "1.0",
        "device_id": DEV,
        "msg_id": msg_id,
        "ts": time.strftime("%Y-%m-%dT%H:%M:%SZ", time.gmtime()),
        "ts_sync": True,
        "uptime_ms": 12000,
        "fw_version": "1.2.3",
        "mode": "live",
        "synthetic": False,
        "campaign_id": cid,
        "state": state,
        "state_sebelumnya": prev,
        "alasan": None,
    })


cli.publish(f"iot5/{TENANT}/{DEV}/ota/status", ota_payload("DOWNLOADING", "OFFERED", f"ota-dl-{run_tag}"), qos=1).wait_for_publish()
for step, seq in enumerate([2, 0, 3, 0, 1]):
    ack_msg = {
        "schema_version": "1.0",
        "device_id": DEV,
        "msg_id": f"ota-ack-{run_tag}-{step}-{seq}",
        "ts": time.strftime("%Y-%m-%dT%H:%M:%SZ", time.gmtime()),
        "ts_sync": True,
        "uptime_ms": 12000 + step * 10,
        "fw_version": "1.2.3",
        "mode": "live",
        "synthetic": False,
        "campaign_id": cid,
        "seq": seq,
        "diterima": True,
        "chunk_hash_cocok": True,
    }
    cli.publish(f"iot5/{TENANT}/{DEV}/ota/ack", json.dumps(ack_msg), qos=1).wait_for_publish()

transisi = [
    ("VERIFYING", "DOWNLOADING"),
    ("READY_TO_BOOT", "VERIFYING"),
    ("REBOOTING", "READY_TO_BOOT"),
    ("SELF_TEST", "REBOOTING"),
    ("CONFIRMED", "SELF_TEST"),
]
for st_baru, st_lama in transisi:
    cli.publish(
        f"iot5/{TENANT}/{DEV}/ota/status",
        ota_payload(st_baru, st_lama, f"ota-{st_baru.lower()}-{run_tag}"),
        qos=1,
    ).wait_for_publish()
time.sleep(2.0)

ring_ota = http_json("/api/ringkasan?include_synthetic=true")
ota_b01 = [o for o in ring_ota["ota_perangkat"] if o["kampanye_id"] == kamp["kampanye_id"] and o["device_id"] == DEV]
assert ota_b01, "Status kampanye OTA tidak muncul di /api/ringkasan"
assert ota_b01[0]["campaign_id"] == cid
assert ota_b01[0]["keadaan"] == "CONFIRMED", f"Keadaan OTA salah: {ota_b01[0]}"
assert ota_b01[0]["potongan_diterima"] == 4, f"Potongan salah (seharusnya 4 dari seq [2,0,3,0,1]): {ota_b01[0]}"

csv_reg = http_text("/api/ota/registri.csv")
assert cid in csv_reg and "CONFIRMED" in csv_reg, "GET /api/ota/registri.csv belum memuat kampanye terbaru"

cli.loop_stop()
cli.disconnect()

ringkasan_teks = (
    "LULUS E2E DASBOR D1-D6 & SERVER OTA MQTT (Lampiran B):\n"
    f"  perangkat={len(ring_ota['perangkat'])}, states={states}\n"
    f"  inferensi all={inf_all['count']} vs non-synthetic={inf_real['count']} (regresi nilai=12.5 ppm ok)\n"
    f"  penghitung total={ring_ota['penghitung']['total']}, laju_jam_ini={ring_ota['laju']['jam_ini']}\n"
    f"  ota kampanye {cid} (#{kamp['kampanye_id']}) keadaan={ota_b01[0]['keadaan']} potongan={ota_b01[0]['potongan_diterima']}/{ota_b01[0]['jumlah_potongan']}\n"
)
Path("hasil").mkdir(exist_ok=True)
Path("hasil/bukti_dasbor_ota.log").write_text(ringkasan_teks, encoding="utf-8", newline="\n")
print(ringkasan_teks.rstrip())
