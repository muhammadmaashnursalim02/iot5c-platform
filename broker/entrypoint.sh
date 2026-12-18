#!/bin/sh
set -eu

MQTT_PORT="${MQTT_PORT:-1884}"
MQTT_BIND="${MQTT_BIND:-0.0.0.0}"
TENANT="${TENANT:-uji}"
MQTT_USER="${MQTT_USER:-platform5c}"
MQTT_PASS="${MQTT_PASS:-}"
MQTT_DEVICES="${MQTT_DEVICES:-}"

if [ -z "$MQTT_PASS" ]; then
  echo "Galat: variabel lingkungan MQTT_PASS wajib diisi pada layanan Mosquitto!" >&2
  exit 1
fi

mkdir -p /mosquitto/config /mosquitto/data

PASSWD_FILE="/mosquitto/config/passwd"
ACL_FILE="/mosquitto/config/acl.runtime.conf"
CONF_FILE="/mosquitto/config/mosquitto.runtime.conf"

rm -f "$PASSWD_FILE"
touch "$PASSWD_FILE"
mosquitto_passwd -b "$PASSWD_FILE" "$MQTT_USER" "$MQTT_PASS"

if [ -n "$MQTT_DEVICES" ]; then
  OLD_IFS="$IFS"
  IFS=','
  for item in $MQTT_DEVICES; do
    item="$(printf '%s' "$item" | sed 's/^[[:space:]]*//;s/[[:space:]]*$//')"
    [ -z "$item" ] && continue
    dev_id="${item%%:*}"
    dev_pass="${item#*:}"
    if [ -z "$dev_id" ] || [ -z "$dev_pass" ] || [ "$dev_id" = "$item" ]; then
      echo "Galat: format entri MQTT_DEVICES tidak sah (harus id:sandi): $item" >&2
      exit 1
    fi
    mosquitto_passwd -b "$PASSWD_FILE" "$dev_id" "$dev_pass"
  done
  IFS="$OLD_IFS"
fi

sed -e "s|__PLATFORM_USER__|${MQTT_USER}|g" \
    -e "s|__TENANT__|${TENANT}|g" \
    /mosquitto/config/acl.template.conf > "$ACL_FILE"

cat > "$CONF_FILE" <<EOF
per_listener_settings false
listener ${MQTT_PORT} ${MQTT_BIND}
allow_anonymous false
password_file ${PASSWD_FILE}
acl_file ${ACL_FILE}
persistence true
persistence_location /mosquitto/data/
max_queued_messages 4096
max_inflight_messages 40
log_dest stdout
log_type error
log_type warning
log_type notice
log_type information
EOF

chmod 0700 "$PASSWD_FILE"
chmod 0644 "$ACL_FILE" "$CONF_FILE"
if id mosquitto >/dev/null 2>&1; then
  chown -R mosquitto:mosquitto /mosquitto/config /mosquitto/data
fi

echo "Mosquitto siap: listener=${MQTT_BIND}:${MQTT_PORT}, tenant=${TENANT}, platform_user=${MQTT_USER}"
exec mosquitto -c "$CONF_FILE"
