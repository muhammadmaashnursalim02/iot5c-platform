import json, sys, time, urllib.request
from pathlib import Path
import paho.mqtt.client as mqtt


def load_env(path=".env"):
    d = {}
    for x in Path(path).read_text(encoding="utf-8").splitlines():
        if "=" in x and not x.lstrip().startswith("#"):
            k, v = x.split("=", 1)
            d[k.strip()] = v.strip().strip("\"'")
    return d


def http_json(base, path):
    with urllib.request.urlopen(base + path, timeout=10) as resp:
        assert resp.status == 200
        return json.loads(resp.read().decode("utf-8"))


def main():
    e = load_env()
    base = f"http://127.0.0.1:{e.get('DASBOR_PORT', '3000')}"
    dev = "g00-b01"
    tenant = e.get("TENANT", "uji")
    creds = dict(x.split(":", 1) for x in e["MQTT_DEVICES"].split(","))

    reg = http_json(base, "/api/ota/registri")
    kamp_list = reg.get("kampanye") or []
    assert kamp_list, "Belum ada kampanye OTA di registri untuk diuji negatif"
    cid = kamp_list[0]["campaign_id"]
    run_tag = str(time.time_ns() // 1_000_000)

    c = mqtt.Client(mqtt.CallbackAPIVersion.VERSION2, client_id=f"uji-negatif-{run_tag}")
    c.username_pw_set(dev, creds[dev])
    c.connect(e.get("MQTT_HOST", "127.0.0.1"), int(e.get("MQTT_PORT", "1884")), 30)
    c.loop_start()

    def pub(state, prev, reason, sufiks):
        p = {
            "schema_version": "1.0",
            "device_id": dev,
            "msg_id": f"neg-{run_tag}-{sufiks}",
            "ts": time.strftime("%Y-%m-%dT%H:%M:%SZ", time.gmtime()),
            "ts_sync": True,
            "uptime_ms": 1,
            "fw_version": "1.2.3",
            "mode": "live",
            "synthetic": True,
            "campaign_id": cid,
            "state": state,
            "state_sebelumnya": prev,
            "alasan": reason,
        }
        c.publish(f"iot5/{tenant}/{dev}/ota/status", json.dumps(p), qos=1).wait_for_publish()

    pub("FAILED", "VERIFYING", "hash_tidak_cocok", "failed")
    pub("ROLLED_BACK", "SELF_TEST", "self_test_gagal", "rollback")
    pub("INVALID_STATE", "OFFERED", None, "invalid")
    c.loop_stop()
    c.disconnect()
    time.sleep(2.0)

    ring = http_json(base, "/api/ringkasan?include_synthetic=true")
    target = [o for o in ring["ota_perangkat"] if o["campaign_id"] == cid and o["device_id"] == dev]
    assert target, f"Kampanye {cid} tidak ditemukan di /api/ringkasan"
    assert target[0]["keadaan"] == "ROLLED_BACK", f"Keadaan seharusnya ROLLED_BACK: {target[0]}"
    assert target[0]["alasan_gagal"] == "self_test_gagal", f"alasan_gagal salah: {target[0]}"

    sm_invalid = [
        s for s in ring["surat_mati"]
        if s["topik"].endswith("/ota/status") and s["alasan"] == "tipe_salah:state" and f"neg-{run_tag}-invalid" in s["cuplikan"]
    ]
    assert sm_invalid, "State tidak sah INVALID_STATE tidak tercatat di surat_mati dengan tipe_salah:state"

    log_teks = (
        f"LULUS UJI NEGATIF OTA ({cid}):\n"
        f"  keadaan={target[0]['keadaan']}, alasan_gagal={target[0]['alasan_gagal']}\n"
        f"  surat_mati_state_tidak_sah_id={sm_invalid[0]['id']} ({sm_invalid[0]['alasan']})\n"
    )
    Path("hasil").mkdir(exist_ok=True)
    Path("hasil/bukti_ota_negatif.log").write_text(log_teks, encoding="utf-8", newline="\n")
    print(log_teks.rstrip())


if __name__ == "__main__":
    try:
        main()
    except Exception as exc:
        print(f"GAGAL UJI NEGATIF OTA: {exc}", file=sys.stderr)
        sys.exit(1)
