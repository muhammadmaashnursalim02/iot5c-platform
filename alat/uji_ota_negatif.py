import json, time, urllib.request
from pathlib import Path
import paho.mqtt.client as mqtt

def env():
 d={}
 for x in Path(".env").read_text().splitlines():
  if "=" in x and not x.lstrip().startswith("#"):
   k,v=x.split("=",1); d[k.strip()]=v.strip().strip("\"'")
 return d
e=env(); dev="g00-b01"; tenant=e.get("TENANT","uji"); creds=dict(x.split(":",1) for x in e["MQTT_DEVICES"].split(","))
c=mqtt.Client(mqtt.CallbackAPIVersion.VERSION2, client_id="uji-negatif-"+str(int(time.time())))
c.username_pw_set(dev,creds[dev]); c.connect(e.get("MQTT_HOST","127.0.0.1"),int(e.get("MQTT_PORT","1884")),30); c.loop_start()
def pub(state, reason, n):
 p={"schema_version":"1.0","device_id":dev,"msg_id":n,"ts":time.strftime("%Y-%m-%dT%H:%M:%SZ",time.gmtime()),"ts_sync":True,"uptime_ms":1,"fw_version":"1.2.3","mode":"live","synthetic":True,"state":state,"alasan":reason}
 c.publish(f"iot5/{tenant}/{dev}/ota/status",json.dumps(p),qos=1).wait_for_publish()
pub("FAILED","hash_tidak_cocok","neg-failed")
pub("ROLLED_BACK","self_test_gagal","neg-rollback")
pub("INVALID_STATE","harus_diabaikan","neg-invalid")
c.loop_stop(); c.disconnect(); time.sleep(2)
print("OTA_NEGATIVE_PUBLISHED")
