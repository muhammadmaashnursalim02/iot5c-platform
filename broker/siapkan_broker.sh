#!/usr/bin/env bash
set -euo pipefail
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
if [ ! -f "$ROOT/.env" ]; then
  echo "Galat: $ROOT/.env belum ada (salin dari .env.contoh)" >&2
  exit 1
fi
set -a
# shellcheck disable=SC1091
source "$ROOT/.env"
set +a

MOSQ_DIR="/c/Program Files/mosquitto"
PASSWD_BIN="$MOSQ_DIR/mosquitto_passwd.exe"
mkdir -p "$ROOT/broker/data"
PASSWD_WIN="$(cygpath -m "$ROOT/broker/passwd")"
ACL_WIN="$(cygpath -m "$ROOT/broker/acl.runtime.conf")"
DATA_WIN="$(cygpath -m "$ROOT/broker/data")"
LOG_WIN="$(cygpath -m "$ROOT/broker/mosquitto.log")"

rm -f "$ROOT/broker/passwd"
touch "$ROOT/broker/passwd"
"$PASSWD_BIN" -b "$PASSWD_WIN" "${MQTT_USER:?}" "${MQTT_PASS:?}"

IFS=',' read -ra DEVS <<< "${MQTT_DEVICES:-}"
for item in "${DEVS[@]}"; do
  [ -z "$item" ] && continue
  u="${item%%:*}"
  p="${item#*:}"
  "$PASSWD_BIN" -b "$PASSWD_WIN" "$u" "$p"
done

sed -e "s|__PLATFORM_USER__|${MQTT_USER}|g" \
    -e "s|__TENANT__|${TENANT}|g" \
    "$ROOT/broker/acl.conf" > "$ROOT/broker/acl.runtime.conf"

sed -e "s|__MQTT_PORT__|${MQTT_PORT:-1884}|g" \
    -e "s|__MQTT_BIND__|${MQTT_BIND:-0.0.0.0}|g" \
    -e "s|__PASSWD_FILE__|${PASSWD_WIN}|g" \
    -e "s|__ACL_FILE__|${ACL_WIN}|g" \
    -e "s|__DATA_DIR__|${DATA_WIN}|g" \
    -e "s|__LOG_FILE__|${LOG_WIN}|g" \
    "$ROOT/broker/mosquitto.conf" > "$ROOT/broker/mosquitto.runtime.conf"

echo "Broker siap: port=${MQTT_PORT:-1884}, tenant=${TENANT}, user_platform=${MQTT_USER}"
