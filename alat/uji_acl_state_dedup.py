#!/usr/bin/env python3
"""Verifikasi end-to-end:
1. ACL Mosquitto (anonim ditolak, sandi salah ditolak, lintas-perangkat & topik ota/offer ditolak)
2. Tiga keadaan perangkat (online, offline_pemberitahuan, offline_hilang via LWT) + fw_version dari telemetri
3. T-MQTT-04: Sesi diputus di tengah pengiriman + deduplikasi (device_id, msg_id) -> hasil/bukti_dedup.log
4. Kolom versi_skema pada surat_mati terisi '1.0'
"""
import datetime, json, os, pathlib, subprocess, sys, time
import paho.mqtt.client as mqtt

ROOT = pathlib.Path(__file__).resolve().parent.parent
PSQL = r"C:\Program Files\PostgreSQL\16\bin\psql.exe"


def muat_env():
    env = dict(os.environ)
    p = ROOT / ".env"
    if p.exists():
        for baris in p.read_text(encoding="utf-8").splitlines():
            baris = baris.strip()
            if baris and not baris.startswith("#") and "=" in baris:
                k, v = baris.split("=", 1)
                env[k.strip()] = v.strip()
    return env


ENV = muat_env()
HOST = ENV.get("MQTT_HOST", "127.0.0.1")
PORT = int(ENV.get("MQTT_PORT", "1884"))
TENANT = ENV.get("TENANT", "uji")
DB_URL = ENV["DATABASE_URL"]
DEVS = dict(item.split(":", 1) for item in ENV["MQTT_DEVICES"].split(",") if ":" in item)


def sql(q: str) -> str:
    r = subprocess.run([PSQL, "-d", DB_URL, "-At", "-F", "|", "-c", q], capture_output=True, text=True)
    if r.returncode != 0:
        raise RuntimeError(f"psql galat: {r.stderr}")
    lines = [ln.strip() for ln in r.stdout.splitlines() if ln.strip() and not ln.strip().startswith(("DELETE ", "UPDATE ", "INSERT "))]
    return "\n".join(lines)


def ts_now():
    return datetime.datetime.now(datetime.timezone.utc).strftime("%Y-%m-%dT%H:%M:%SZ")


def payload_dasar(dev, msg_id, fw="1.2.0"):
    return {
        "schema_version": "1.0",
        "device_id": dev,
        "msg_id": msg_id,
        "ts": ts_now(),
        "ts_sync": True,
        "uptime_ms": 1000,
        "fw_version": fw,
        "mode": "replay",
        "synthetic": True,
    }


def payload_state(dev, status, alasan, tag):
    m = payload_dasar(dev, f"{dev}-st-{tag}")
    m.update(status=status, alasan=alasan, slot_aktif="A")
    return json.dumps(m)


def payload_inf(dev, seq, seri, fw="1.2.0"):
    m = payload_dasar(dev, f"{dev}-{seri}-{seq:04d}", fw=fw)
    m.update(
        model_id="P2-v1",
        tugas="klasifikasi",
        label="etanol",
        skor=[0.9, 0.1],
        latensi_inferensi_us=115,
    )
    return json.dumps(m)


def coba_konek(cid, user=None, pw=None) -> int:
    kode = {"rc": -1}
    ev = False

    def on_connect(client, userdata, flags, reason_code, properties):
        nonlocal ev
        kode["rc"] = reason_code.value if hasattr(reason_code, "value") else int(reason_code)
        ev = True

    c = mqtt.Client(mqtt.CallbackAPIVersion.VERSION2, client_id=cid)
    c.on_connect = on_connect
    if user is not None:
        c.username_pw_set(user, pw)
    try:
        c.connect(HOST, PORT, keepalive=10)
        c.loop_start()
        t0 = time.time()
        while not ev and time.time() - t0 < 3.0:
            time.sleep(0.05)
        c.loop_stop()
        c.disconnect()
    except Exception:
        pass
    return kode["rc"]


def main():
    hasil_dir = ROOT / "hasil"
    hasil_dir.mkdir(exist_ok=True)
    catatan = []

    def catat(teks):
        print(teks)
        catatan.append(teks)

    # Bersihkan jejak uji ACL/dedup sebelumnya agar angka deterministik
    sql("DELETE FROM telemetri WHERE msg_id LIKE '%-acl-%' OR msg_id LIKE '%-st-%' OR msg_id LIKE '%-dedup-%';")
    sql("DELETE FROM surat_mati WHERE topik LIKE '%/acl_uji%';")
    sql("DELETE FROM perangkat WHERE device_id IN ('g00-b01','g00-b02','g00-b03');")
    sql("DELETE FROM penghitung WHERE device_id IN ('g00-b01','g00-b02','g00-b03');")

    catat("=== 1. UJI ACL MOSQUITTO ===")
    rc_anon = coba_konek("uji-anon", None, None)
    rc_salah = coba_konek("uji-salah", "g00-b01", "sandi-ngawur")
    rc_sah = coba_konek("uji-sah", "g00-b01", DEVS["g00-b01"])
    catat(f"anonim_rc={rc_anon} (wajib !=0), sandi_salah_rc={rc_salah} (wajib !=0), sah_rc={rc_sah} (wajib ==0)")
    assert rc_anon != 0, "Koneksi anonim seharusnya ditolak!"
    assert rc_salah != 0, "Sandi salah seharusnya ditolak!"
    assert rc_sah == 0, "Kredensial perangkat sah seharusnya diterima!"

    # g00-b01 mencoba menyusup ke topik g00-b02 dan topik ota/offer
    c1 = mqtt.Client(mqtt.CallbackAPIVersion.VERSION2, client_id="acl-g00-b01")
    c1.username_pw_set("g00-b01", DEVS["g00-b01"])
    c1.connect(HOST, PORT, keepalive=10)
    c1.loop_start()
    # Coba langganan lintas perangkat
    diterima_lintas = []
    c1.on_message = lambda cl, ud, msg: diterima_lintas.append(msg.topic)
    c1.subscribe(f"iot5/{TENANT}/g00-b02/#", qos=1)
    time.sleep(0.2)
    # Coba publish lintas perangkat & ke ota/offer
    c1.publish(f"iot5/{TENANT}/g00-b02/telemetry/inference", payload_inf("g00-b02", 1, "acl"), qos=0)
    c1.publish(f"iot5/{TENANT}/g00-b01/ota/offer", json.dumps({"versi": "9.9.9"}), qos=0)
    time.sleep(0.4)

    # Sementara g00-b02 asli menerbitkan 1 pesan sah untuk memastikan g00-b01 tidak bisa menyadapnya
    c2_tes = mqtt.Client(mqtt.CallbackAPIVersion.VERSION2, client_id="acl-g00-b02")
    c2_tes.username_pw_set("g00-b02", DEVS["g00-b02"])
    c2_tes.connect(HOST, PORT, keepalive=10)
    c2_tes.loop_start()
    c2_tes.publish(f"iot5/{TENANT}/g00-b02/telemetry/inference", payload_inf("g00-b02", 99, "acl"), qos=1).wait_for_publish()
    time.sleep(0.5)
    c2_tes.loop_stop()
    c2_tes.disconnect()
    c1.loop_stop()
    c1.disconnect()

    lintas_db = int(sql("SELECT count(*) FROM telemetri WHERE msg_id='g00-b02-acl-0001';"))
    sah_b02_db = int(sql("SELECT count(*) FROM telemetri WHERE msg_id='g00-b02-acl-0099';"))
    catat(f"publish_lintas_perangkat_masuk_db={lintas_db} (wajib 0), sadap_lintas_perangkat={len(diterima_lintas)} (wajib 0), publish_sah_b02={sah_b02_db} (wajib 1)")
    assert lintas_db == 0, "ACL gagal menahan publish lintas perangkat!"
    assert len(diterima_lintas) == 0, "ACL gagal menahan subscribe lintas perangkat!"
    assert sah_b02_db == 1, "Pesan sah g00-b02 tidak tercatat di DB!"

    catat("\n=== 2. UJI 3 KEADAAN PERANGKAT (ONLINE, OFFLINE_PEMBERITAHUAN, OFFLINE_HILANG/LWT) ===")
    # Perangkat 1: online + telemetri fw_version 1.2.3
    d1 = mqtt.Client(mqtt.CallbackAPIVersion.VERSION2, client_id="st-g00-b01")
    d1.username_pw_set("g00-b01", DEVS["g00-b01"])
    d1.connect(HOST, PORT, keepalive=15)
    d1.loop_start()
    d1.publish(f"iot5/{TENANT}/g00-b01/state/online", payload_state("g00-b01", "online", "boot", "on1"), qos=1, retain=True).wait_for_publish()
    d1.publish(f"iot5/{TENANT}/g00-b01/telemetry/inference", payload_inf("g00-b01", 1, "st", fw="1.2.3"), qos=1).wait_for_publish()

    # Perangkat 2: online lalu shutdown bersih (offline_pemberitahuan)
    d2 = mqtt.Client(mqtt.CallbackAPIVersion.VERSION2, client_id="st-g00-b02")
    d2.username_pw_set("g00-b02", DEVS["g00-b02"])
    d2.connect(HOST, PORT, keepalive=15)
    d2.loop_start()
    d2.publish(f"iot5/{TENANT}/g00-b02/state/online", payload_state("g00-b02", "online", "boot", "on2"), qos=1, retain=True).wait_for_publish()
    time.sleep(0.2)
    d2.publish(f"iot5/{TENANT}/g00-b02/state/online", payload_state("g00-b02", "offline", "shutdown", "sd2"), qos=1, retain=True).wait_for_publish()
    time.sleep(0.2)
    d2.loop_stop()
    d2.disconnect()

    # Perangkat 3: online dengan LWT keepalive=2, lalu soket TCP diputus mendadak tanpa DISCONNECT (offline_hilang)
    d3 = mqtt.Client(mqtt.CallbackAPIVersion.VERSION2, client_id="st-g00-b03")
    d3.username_pw_set("g00-b03", DEVS["g00-b03"])
    d3.will_set(f"iot5/{TENANT}/g00-b03/state/online", payload_state("g00-b03", "offline", "will", "lwt3"), qos=1, retain=True)
    d3.connect(HOST, PORT, keepalive=2)
    d3.publish(f"iot5/{TENANT}/g00-b03/state/online", payload_state("g00-b03", "online", "boot", "on3"), qos=1, retain=True)
    for _ in range(10):
        d3.loop(timeout=0.05)
    time.sleep(0.3)
    # Putus paksa soket mentah agar broker memicu LWT
    soket_mentah = d3.socket()
    if soket_mentah is not None:
        soket_mentah.close()
    # Tunggu 1.5x keepalive (~4.5 detik) agar Mosquitto menembakkan LWT
    time.sleep(4.8)

    baris_perangkat = sql("SELECT device_id, keadaan, alasan_state, fw_version FROM perangkat WHERE device_id IN ('g00-b01','g00-b02','g00-b03') ORDER BY device_id;")
    catat("Tabel perangkat:\n" + baris_perangkat)
    peta_p = {}
    for b in baris_perangkat.splitlines():
        k = b.split("|")
        peta_p[k[0]] = (k[1], k[2], k[3])
    assert peta_p["g00-b01"][0] == "online" and peta_p["g00-b01"][2] == "1.2.3", f"g00-b01 salah: {peta_p.get('g00-b01')}"
    assert peta_p["g00-b02"][0] == "offline_pemberitahuan" and peta_p["g00-b02"][1] == "shutdown", f"g00-b02 salah: {peta_p.get('g00-b02')}"
    assert peta_p["g00-b03"][0] == "offline_hilang" and peta_p["g00-b03"][1] == "will", f"g00-b03 LWT salah: {peta_p.get('g00-b03')}"

    catat("\n=== 3. UJI T-MQTT-04: SESI DIPUTUS DI TENGAH PENGIRIMAN & DEDUPLIKASI ===")
    # Reset penghitung g00-b01 khusus untuk audit bersih T-MQTT-04
    sql("DELETE FROM penghitung WHERE device_id='g00-b01';")
    # Tahap A: kirim seq 1..5 pada koneksi pertama, lalu putus paksa soket di tengah sesi
    s1 = mqtt.Client(mqtt.CallbackAPIVersion.VERSION2, client_id="dedup-g00-b01", clean_session=False)
    s1.username_pw_set("g00-b01", DEVS["g00-b01"])
    s1.connect(HOST, PORT, keepalive=15)
    for seq in range(1, 6):
        s1.publish(f"iot5/{TENANT}/g00-b01/telemetry/inference", payload_inf("g00-b01", seq, "dedup", fw="1.2.3"), qos=1)
        for _ in range(5):
            s1.loop(timeout=0.02)
    if s1.socket() is not None:
        s1.socket().close()
    time.sleep(0.4)

    # Tahap B: sambung ulang sesi yang sama, kirim ulang seq 3..5 (simulasi pesan belum ter-ACK saat putus) + seq 6..10
    s2 = mqtt.Client(mqtt.CallbackAPIVersion.VERSION2, client_id="dedup-g00-b01", clean_session=False)
    s2.username_pw_set("g00-b01", DEVS["g00-b01"])
    s2.connect(HOST, PORT, keepalive=15)
    s2.loop_start()
    for seq in [3, 4, 5, 6, 7, 8, 9, 10]:
        s2.publish(f"iot5/{TENANT}/g00-b01/telemetry/inference", payload_inf("g00-b01", seq, "dedup", fw="1.2.3"), qos=1).wait_for_publish()
    # Sekalian kirim 1 surat mati untuk verifikasi versi_skema
    s2.publish(f"iot5/{TENANT}/g00-b01/telemetry/raw", "{rusak_acl_uji", qos=1).wait_for_publish()
    time.sleep(0.8)
    s2.loop_stop()
    s2.disconnect()
    d1.loop_stop()
    d1.disconnect()

    unik_db = int(sql("SELECT count(*) FROM telemetri WHERE device_id='g00-b01' AND msg_id LIKE 'g00-b01-dedup-%';"))
    stat_hitung = sql("SELECT coalesce(sum(diterima),0), coalesce(sum(duplikat),0), coalesce(sum(ditolak),0) FROM penghitung WHERE device_id='g00-b01';")
    diterima_n, duplikat_n, ditolak_n = [int(x) for x in stat_hitung.split("|")]
    versi_sm = sql("SELECT alasan, versi_skema FROM surat_mati ORDER BY id DESC LIMIT 1;")

    catat(f"transmisi_dikirim=13 (10 unik + 3 kirim_ulang), baris_unik_db={unik_db}")
    catat(f"penghitung_g00_b01: diterima={diterima_n}, duplikat={duplikat_n}, ditolak={ditolak_n}")
    catat(f"surat_mati_terakhir: {versi_sm}")

    assert unik_db == 10, f"Seharusnya tepat 10 baris unik di DB, dapat {unik_db}"
    assert diterima_n == 10 and duplikat_n == 3 and ditolak_n == 1, f"Penghitung tidak cocok: {stat_hitung}"
    assert versi_sm == "json_tidak_sah|1.0", f"versi_skema surat_mati salah: {versi_sm}"

    bukti = hasil_dir / "bukti_dedup.log"
    bukti.write_text("\n".join(catatan) + "\n", encoding="utf-8", newline="\n")
    print(f"\nSEMUA UJI LULUS -> {bukti}")


if __name__ == "__main__":
    main()
