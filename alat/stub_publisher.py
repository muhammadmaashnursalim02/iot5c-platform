#!/usr/bin/env python3
"""Stub publisher 5A. Butuh: pip install paho-mqtt. Kredensial dari env, bukan kode."""
import json, os, sys, time, datetime
import paho.mqtt.client as mqtt
T=os.environ.get("TENANT","uji"); D=os.environ.get("DEVICE_ID","g00-b01")
def base(n,topik_id=None):
    return {"schema_version":"1.0","device_id":topik_id or D,"msg_id":f"{D}-{n:09d}",
        "ts":datetime.datetime.now(datetime.timezone.utc).strftime("%Y-%m-%dT%H:%M:%SZ"),
        "ts_sync":True,"uptime_ms":n*1000,"fw_version":"0.0.0","mode":"replay","synthetic":True}
def inf(n):
    m=base(n); m.update(model_id="P2-v1",model_sha256="0"*64,tugas="klasifikasi",label="etanol",label_idx=0,
      skor=[1,0,0,0,0,0],nilai=None,nilai_satuan=None,latensi_inferensi_us=100,sumber_cuplikan="stub"); return m
kasus={
 "ok":lambda n:json.dumps(inf(n)),
 "duplikat":lambda n:json.dumps(inf(1)),
 "bukan_json":lambda n:"{rusak",
 "versi_salah":lambda n:json.dumps({**inf(n),"schema_version":"9.9"}),
 "medan_hilang":lambda n:json.dumps({k:v for k,v in inf(n).items() if k!="msg_id"}),
 "tipe_salah":lambda n:json.dumps({**inf(n),"ts_sync":"ya"}),
 "id_beda":lambda n:json.dumps({**inf(n),"device_id":"orang-lain"}),
 "terlalu_besar":lambda n:json.dumps({**inf(n),"sumber_cuplikan":"x"*5000}),
 "injeksi":lambda n:json.dumps({**inf(n),"label":"a&b\\textbf{x}\\input{/etc/passwd}"}),
}
if __name__=="__main__":
    jenis=sys.argv[1] if len(sys.argv)>1 else "ok"; jml=int(sys.argv[2]) if len(sys.argv)>2 else 5
    c=mqtt.Client(mqtt.CallbackAPIVersion.VERSION2)
    if os.environ.get("MQTT_USER"): c.username_pw_set(os.environ["MQTT_USER"],os.environ.get("MQTT_PASS",""))
    c.connect(os.environ.get("MQTT_HOST","localhost"),int(os.environ.get("MQTT_PORT","1883"))); c.loop_start()
    for n in range(1,jml+1):
        c.publish(f"iot5/{T}/{D}/telemetry/inference",kasus[jenis](n),qos=1); time.sleep(0.2)
    time.sleep(1); c.loop_stop()
