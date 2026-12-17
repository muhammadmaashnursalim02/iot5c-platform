#include <Arduino.h>
#include <WiFi.h>
#include <Preferences.h>
#include <time.h>

#include "mqtt_client.h"
#include "cJSON.h"
#include "esp_ota_ops.h"
#include "esp_partition.h"
#include "esp_app_format.h"
#include "esp_system.h"
#include "esp_timer.h"
#include "esp_sntp.h"
#include "driver/temperature_sensor.h"
#include "mbedtls/base64.h"
#include "mbedtls/sha256.h"

#include "secrets.h"
#include "fw_variant.h"

#ifndef FW_VERSION_STR
#define FW_VERSION_STR "1.2.3"
#endif

#ifndef FW_VERSION_CODE
#define FW_VERSION_CODE 10203
#endif

#ifndef FORCE_SELF_TEST_FAIL
#define FORCE_SELF_TEST_FAIL 0
#endif

#ifndef MAX_OTA_CHUNKS
#define MAX_OTA_CHUNKS 2048
#endif

#ifndef OTA_MAX_SIZE_BYTES
#define OTA_MAX_SIZE_BYTES (3 * 1024 * 1024)
#endif

// Model TinyML acuan tertanam (6 kelas / replay deterministik di chip untuk uji T-OTA B.4 & mode replay)
static const float kRefFeatures[8] = {0.42f, -0.18f, 1.05f, 0.77f, -0.51f, 0.33f, 0.89f, 0.14f};
static const int8_t kRefWeights[6][8] = {
    { 38, -12,  45,  29, -24,  18,  41,  10}, // etanol (harus menang = kelas 0)
    {-20,  31, -15,  10,  22, -18,  -9,  25},
    { 12, -25,  -8,  14,  30, -11,   5, -19},
    {-14,   8,  20, -28,  16,  33, -12,   7},
    {  5,  19, -22,  -7, -15,  27,  14, -23},
    {-30, -10,  11, -19,  12,  -9,  20,  31}
};
static const char* kKelasNames[6] = {
    "etanol", "arabika_grade_a", "robusta_b", "asetaldehida", "etil_asetat", "udara_bersih"
};

static Preferences prefs;
static uint32_t g_boot_count = 0;
static uint32_t g_msg_seq = 0;
static uint32_t g_reconnect_count = 0;
static uint32_t g_pub_fail_count = 0;
static esp_mqtt_client_handle_t g_mqtt = nullptr;
static volatile bool g_mqtt_connected = false;
static bool g_sntp_started = false;
static bool g_boot_handled = false;
static temperature_sensor_handle_t g_tsens = nullptr;

static char g_slot_aktif[4] = "A";
static char g_slot_sasaran[4] = "B";
static char g_reset_reason[32] = "unknown";

// State mesin OTA aktif
struct OtaSession {
    bool active = false;
    bool failed = false;
    char campaign_id[68] = {0};
    char fw_version[32] = {0};
    int32_t fw_version_code = 0;
    char fw_sha256[68] = {0};
    uint32_t fw_size_byte = 0;
    uint32_t chunk_size_byte = 1024;
    uint32_t chunk_count = 0;
    int32_t timeout_unduh_s = 300;
    int32_t timeout_self_test_s = 120;
    uint32_t received_count = 0;
    int64_t start_us = 0;
    const esp_partition_t* passive_part = nullptr;
    esp_ota_handle_t handle = 0;
    uint8_t bitmap[MAX_OTA_CHUNKS] = {0};
};
static OtaSession g_ota;

// Penampung fragmen MQTT masuk jika data_len < total_data_len
static char* g_rx_buf = nullptr;
static int g_rx_total = 0;
static int g_rx_len = 0;
static char g_rx_topic[160] = {0};

// Jadwal reboot setelah SELF_TEST gagal atau READY_TO_BOOT -> REBOOTING
static volatile bool g_pending_reboot = false;
static volatile bool g_pending_rollback_reboot = false;
static uint64_t g_reboot_at_ms = 0;

static void make_topic(char* out, size_t cap, const char* subtopik) {
    snprintf(out, cap, "iot5/%s/%s/%s", MQTT_TENANT, DEVICE_ID, subtopik);
}

static void next_msg_id(char* out, size_t cap, const char* tag) {
    g_msg_seq++;
    snprintf(out, cap, "%s-b%lu-%s-%lu",
             DEVICE_ID,
             (unsigned long)g_boot_count,
             tag,
             (unsigned long)g_msg_seq);
}

static bool get_iso_ts(char* out, size_t cap) {
    time_t now = time(nullptr);
    struct tm tm_utc;
    if (now >= 1700000000L && gmtime_r(&now, &tm_utc) != nullptr) {
        snprintf(out, cap, "%04d-%02d-%02dT%02d:%02d:%02dZ",
                 tm_utc.tm_year + 1900,
                 tm_utc.tm_mon + 1,
                 tm_utc.tm_mday,
                 tm_utc.tm_hour,
                 tm_utc.tm_min,
                 tm_utc.tm_sec);
        return true;
    }
    snprintf(out, cap, "1970-01-01T00:00:00Z");
    return false;
}

static const char* reset_reason_str(esp_reset_reason_t r) {
    switch (r) {
        case ESP_RST_POWERON: return "poweron";
        case ESP_RST_SW: return "sw_reset";
        case ESP_RST_PANIC: return "panic";
        case ESP_RST_INT_WDT: return "int_wdt";
        case ESP_RST_TASK_WDT: return "task_wdt";
        case ESP_RST_WDT: return "wdt";
        case ESP_RST_BROWNOUT: return "brownout";
        default: return "other";
    }
}

static void detect_slots() {
    const esp_partition_t* run = esp_ota_get_running_partition();
    if (run && run->subtype == ESP_PARTITION_SUBTYPE_APP_OTA_1) {
        strcpy(g_slot_aktif, "B");
        strcpy(g_slot_sasaran, "A");
    } else {
        strcpy(g_slot_aktif, "A");
        strcpy(g_slot_sasaran, "B");
    }
}

static int mqtt_pub_json(const char* subtopik, cJSON* root, int qos, int retain) {
    if (!g_mqtt || !g_mqtt_connected) {
        g_pub_fail_count++;
        return -1;
    }
    char topic[160];
    make_topic(topic, sizeof(topic), subtopik);
    char* str = cJSON_PrintUnformatted(root);
    if (!str) {
        g_pub_fail_count++;
        return -1;
    }
    int mid = esp_mqtt_client_publish(g_mqtt, topic, str, strlen(str), qos, retain);
    if (mid < 0) {
        g_pub_fail_count++;
        Serial.printf("[MQTT] Gagal terbit %s (mid=%d)\n", topic, mid);
    }
    cJSON_free(str);
    return mid;
}

static void add_common_fields(cJSON* root, const char* tag) {
    char msg_id[96];
    char ts_buf[32];
    next_msg_id(msg_id, sizeof(msg_id), tag);
    bool synced = get_iso_ts(ts_buf, sizeof(ts_buf));

    cJSON_AddStringToObject(root, "schema_version", "1.0");
    cJSON_AddStringToObject(root, "device_id", DEVICE_ID);
    cJSON_AddStringToObject(root, "msg_id", msg_id);
    cJSON_AddStringToObject(root, "ts", ts_buf);
    cJSON_AddBoolToObject(root, "ts_sync", synced);
    cJSON_AddNumberToObject(root, "uptime_ms", (double)millis());
    cJSON_AddStringToObject(root, "fw_version", FW_VERSION_STR);
    cJSON_AddStringToObject(root, "mode", "replay");
    cJSON_AddBoolToObject(root, "synthetic", false);
}

static void pub_state_online(const char* status_val, const char* alasan_val) {
    cJSON* root = cJSON_CreateObject();
    add_common_fields(root, "st");
    cJSON_AddStringToObject(root, "status", status_val);
    cJSON_AddStringToObject(root, "alasan", alasan_val);
    cJSON_AddStringToObject(root, "slot_aktif", g_slot_aktif);
    mqtt_pub_json("state/online", root, 1, 1);
    cJSON_Delete(root);
}

static void pub_ota_status(const char* cid, const char* state_val, const char* prev_val,
                           const char* alasan_val, uint32_t rx, uint32_t total,
                           const char* fw_target) {
    cJSON* root = cJSON_CreateObject();
    add_common_fields(root, "ota");
    if (cid && cid[0]) cJSON_AddStringToObject(root, "campaign_id", cid);
    cJSON_AddStringToObject(root, "state", state_val);
    if (prev_val && prev_val[0]) {
        cJSON_AddStringToObject(root, "state_sebelumnya", prev_val);
    } else {
        cJSON_AddNullToObject(root, "state_sebelumnya");
    }
    if (alasan_val && alasan_val[0]) {
        cJSON_AddStringToObject(root, "alasan", alasan_val);
    } else {
        cJSON_AddNullToObject(root, "alasan");
    }
    cJSON_AddNumberToObject(root, "chunk_diterima", (double)rx);
    cJSON_AddNumberToObject(root, "chunk_total", (double)total);
    cJSON_AddStringToObject(root, "fw_version_berjalan", FW_VERSION_STR);
    cJSON_AddStringToObject(root, "fw_version_sasaran", fw_target ? fw_target : FW_VERSION_STR);
    cJSON_AddStringToObject(root, "slot_aktif", g_slot_aktif);
    cJSON_AddStringToObject(root, "slot_sasaran", g_slot_sasaran);
    mqtt_pub_json("ota/status", root, 1, 0);
    cJSON_Delete(root);
    Serial.printf("[OTA] status %s -> %s (alasan=%s, chunk=%lu/%lu, cid=%s)\n",
                  prev_val ? prev_val : "null",
                  state_val,
                  alasan_val ? alasan_val : "null",
                  (unsigned long)rx, (unsigned long)total,
                  cid ? cid : "-");
}

static void pub_ota_ack(const char* cid, int seq, bool diterima, bool hash_ok) {
    cJSON* root = cJSON_CreateObject();
    add_common_fields(root, "ack");
    cJSON_AddStringToObject(root, "campaign_id", cid);
    cJSON_AddNumberToObject(root, "seq", seq);
    cJSON_AddBoolToObject(root, "diterima", diterima);
    cJSON_AddBoolToObject(root, "chunk_hash_cocok", hash_ok);
    mqtt_pub_json("ota/ack", root, 1, 0);
    cJSON_Delete(root);
}

static void run_embedded_inference(int* out_cls, int64_t* out_us, float* out_probs) {
    int64_t t0 = esp_timer_get_time();
    float logits[6];
    float max_l = -1e9f;
    int best = 0;
    for (int c = 0; c < 6; c++) {
        float acc = 0.0f;
        for (int j = 0; j < 8; j++) {
            acc += kRefFeatures[j] * ((float)kRefWeights[c][j] / 64.0f);
        }
        logits[c] = acc;
        if (acc > max_l) {
            max_l = acc;
            best = c;
        }
    }
    float sum = 0.0f;
    for (int c = 0; c < 6; c++) {
        out_probs[c] = expf(logits[c] - max_l);
        sum += out_probs[c];
    }
    for (int c = 0; c < 6; c++) {
        out_probs[c] /= sum;
    }
    int64_t t1 = esp_timer_get_time();
    *out_cls = best;
    *out_us = (t1 > t0) ? (t1 - t0) : 1;
}

static void pub_telemetry_health() {
    cJSON* root = cJSON_CreateObject();
    add_common_fields(root, "hlth");
    cJSON_AddNumberToObject(root, "heap_bebas_byte", (double)esp_get_free_heap_size());
    cJSON_AddNumberToObject(root, "rssi_dbm", (double)WiFi.RSSI());
    cJSON_AddNumberToObject(root, "reconnect_count", (double)g_reconnect_count);
    cJSON_AddNumberToObject(root, "publish_gagal_count", (double)g_pub_fail_count);
    cJSON_AddStringToObject(root, "reset_reason", g_reset_reason);
    cJSON_AddStringToObject(root, "slot_aktif", g_slot_aktif);
    if (g_tsens) {
        float t_c = 0.0f;
        if (temperature_sensor_get_celsius(g_tsens, &t_c) == ESP_OK) {
            cJSON_AddNumberToObject(root, "suhu_chip_c", roundf(t_c * 100.0f) / 100.0f);
        }
    }
    mqtt_pub_json("telemetry/health", root, 1, 0);
    cJSON_Delete(root);
}

static void pub_telemetry_inference(uint32_t sample_idx) {
    int cls = 0;
    int64_t lat_us = 0;
    float probs[6];
    run_embedded_inference(&cls, &lat_us, probs);

    cJSON* root = cJSON_CreateObject();
    add_common_fields(root, "inf");
    cJSON_AddStringToObject(root, "model_id", "esp32s3-ref-tinyml-v1");
    cJSON_AddStringToObject(root, "model_sha256", "0000000000000000000000000000000000000000000000000000000000000000");
    cJSON_AddStringToObject(root, "tugas", "klasifikasi");
    cJSON_AddStringToObject(root, "label", kKelasNames[cls]);
    cJSON_AddNumberToObject(root, "label_idx", cls);
    cJSON* arr = cJSON_CreateArray();
    for (int i = 0; i < 6; i++) {
        cJSON_AddItemToArray(arr, cJSON_CreateNumber(roundf(probs[i] * 10000.0f) / 10000.0f));
    }
    cJSON_AddItemToObject(root, "skor", arr);
    cJSON_AddNullToObject(root, "nilai");
    cJSON_AddNullToObject(root, "nilai_satuan");
    cJSON_AddNumberToObject(root, "latensi_inferensi_us", (double)lat_us);
    char src[64];
    snprintf(src, sizeof(src), "esp32s3_replay_ref:%lu", (unsigned long)sample_idx);
    cJSON_AddStringToObject(root, "sumber_cuplikan", src);
    mqtt_pub_json("telemetry/inference", root, 1, 0);
    cJSON_Delete(root);
    Serial.printf("[INF] replay label=%s latensi=%lld us ts_sync=%d\n",
                  kKelasNames[cls], (long long)lat_us, (time(nullptr) >= 1700000000L) ? 1 : 0);
}

static void sha256_hex_bytes(const uint8_t* data, size_t len, char* out_hex65) {
    uint8_t digest[32];
    mbedtls_sha256_context ctx;
    mbedtls_sha256_init(&ctx);
    mbedtls_sha256_starts(&ctx, 0);
    mbedtls_sha256_update(&ctx, data, len);
    mbedtls_sha256_finish(&ctx, digest);
    mbedtls_sha256_free(&ctx);
    for (int i = 0; i < 32; i++) {
        sprintf(out_hex65 + i * 2, "%02x", digest[i]);
    }
    out_hex65[64] = '\0';
}

static void reset_ota_session(bool abort_handle) {
    if (abort_handle && g_ota.handle != 0) {
        esp_ota_abort(g_ota.handle);
        g_ota.handle = 0;
    }
    g_ota.active = false;
    g_ota.failed = false;
    g_ota.received_count = 0;
    memset(g_ota.bitmap, 0, sizeof(g_ota.bitmap));
}

static bool verify_partition_sha256(const esp_partition_t* part, uint32_t total_len, const char* expected_hex) {
    uint8_t buf[1024];
    mbedtls_sha256_context ctx;
    mbedtls_sha256_init(&ctx);
    mbedtls_sha256_starts(&ctx, 0);
    uint32_t off = 0;
    while (off < total_len) {
        uint32_t chunk = total_len - off;
        if (chunk > sizeof(buf)) chunk = sizeof(buf);
        esp_err_t err = esp_partition_read(part, off, buf, chunk);
        if (err != ESP_OK) {
            mbedtls_sha256_free(&ctx);
            Serial.printf("[OTA] Gagal baca partisi saat verifikasi hash: %s\n", esp_err_to_name(err));
            return false;
        }
        mbedtls_sha256_update(&ctx, buf, chunk);
        off += chunk;
    }
    uint8_t digest[32];
    mbedtls_sha256_finish(&ctx, digest);
    mbedtls_sha256_free(&ctx);
    char actual[65];
    for (int i = 0; i < 32; i++) sprintf(actual + i * 2, "%02x", digest[i]);
    actual[64] = '\0';
    bool ok = (strcasecmp(actual, expected_hex) == 0);
    Serial.printf("[OTA] SHA-256 total=%s cocok=%d\n", actual, ok ? 1 : 0);
    return ok;
}

static void handle_ota_offer(const char* payload, int len) {
    cJSON* doc = cJSON_ParseWithLength(payload, len);
    if (!doc) {
        Serial.println("[OTA] ota/offer JSON tidak sah");
        return;
    }
    const cJSON* j_cid = cJSON_GetObjectItemCaseSensitive(doc, "campaign_id");
    const cJSON* j_dev = cJSON_GetObjectItemCaseSensitive(doc, "device_id");
    const cJSON* j_ver = cJSON_GetObjectItemCaseSensitive(doc, "fw_version");
    const cJSON* j_vcode = cJSON_GetObjectItemCaseSensitive(doc, "fw_version_code");
    const cJSON* j_minv = cJSON_GetObjectItemCaseSensitive(doc, "min_fw_version_code");
    const cJSON* j_allow = cJSON_GetObjectItemCaseSensitive(doc, "allow_downgrade");
    const cJSON* j_sha = cJSON_GetObjectItemCaseSensitive(doc, "fw_sha256");
    const cJSON* j_size = cJSON_GetObjectItemCaseSensitive(doc, "fw_size_byte");
    const cJSON* j_csize = cJSON_GetObjectItemCaseSensitive(doc, "chunk_size_byte");
    const cJSON* j_ccnt = cJSON_GetObjectItemCaseSensitive(doc, "chunk_count");
    const cJSON* j_tunduh = cJSON_GetObjectItemCaseSensitive(doc, "timeout_unduh_s");
    const cJSON* j_tst = cJSON_GetObjectItemCaseSensitive(doc, "timeout_self_test_s");

    if (!cJSON_IsString(j_cid) || !cJSON_IsString(j_ver) || !cJSON_IsNumber(j_vcode) ||
        !cJSON_IsString(j_sha) || !cJSON_IsNumber(j_size) || !cJSON_IsNumber(j_csize) || !cJSON_IsNumber(j_ccnt)) {
        pub_ota_status(cJSON_IsString(j_cid) ? j_cid->valuestring : "", "FAILED", "OFFERED",
                       "manifes_tidak_sah", 0, 0, FW_VERSION_STR);
        cJSON_Delete(doc);
        return;
    }
    if (cJSON_IsString(j_dev) && strcmp(j_dev->valuestring, DEVICE_ID) != 0) {
        cJSON_Delete(doc);
        return;
    }

    const char* cid = j_cid->valuestring;
    const char* fw_target = j_ver->valuestring;
    int32_t vcode = (int32_t)j_vcode->valuedouble;
    int32_t minv = cJSON_IsNumber(j_minv) ? (int32_t)j_minv->valuedouble : 0;
    bool allow_down = cJSON_IsBool(j_allow) ? cJSON_IsTrue(j_allow) : false;
    uint32_t fsize = (uint32_t)j_size->valuedouble;
    uint32_t csize = (uint32_t)j_csize->valuedouble;
    uint32_t ccnt = (uint32_t)j_ccnt->valuedouble;

    pub_ota_status(cid, "OFFERED", "IDLE", nullptr, 0, ccnt, fw_target);

    if (FW_VERSION_CODE < minv) {
        pub_ota_status(cid, "FAILED", "OFFERED", "manifes_tidak_sah", 0, ccnt, fw_target);
        cJSON_Delete(doc);
        return;
    }
    if (!allow_down && vcode <= FW_VERSION_CODE) {
        pub_ota_status(cid, "FAILED", "OFFERED", "versi_turun", 0, ccnt, fw_target);
        cJSON_Delete(doc);
        return;
    }

    const esp_partition_t* passive = esp_ota_get_next_update_partition(nullptr);
    if (!passive || fsize == 0 || fsize > passive->size || ccnt == 0 || ccnt > MAX_OTA_CHUNKS || csize == 0 || csize > 4096) {
        pub_ota_status(cid, "FAILED", "OFFERED",
                       (passive && fsize > passive->size) ? "ukuran_melebihi_slot" : "manifes_tidak_sah",
                       0, ccnt, fw_target);
        cJSON_Delete(doc);
        return;
    }

    reset_ota_session(true);
    strlcpy(g_ota.campaign_id, cid, sizeof(g_ota.campaign_id));
    strlcpy(g_ota.fw_version, fw_target, sizeof(g_ota.fw_version));
    g_ota.fw_version_code = vcode;
    strlcpy(g_ota.fw_sha256, j_sha->valuestring, sizeof(g_ota.fw_sha256));
    g_ota.fw_size_byte = fsize;
    g_ota.chunk_size_byte = csize;
    g_ota.chunk_count = ccnt;
    g_ota.timeout_unduh_s = cJSON_IsNumber(j_tunduh) ? (int32_t)j_tunduh->valuedouble : 300;
    g_ota.timeout_self_test_s = cJSON_IsNumber(j_tst) ? (int32_t)j_tst->valuedouble : 120;
    g_ota.passive_part = passive;
    g_ota.start_us = esp_timer_get_time();

    Serial.printf("[OTA] Memulai esp_ota_begin pada partisi %s (size=%lu, chunks=%lu)\n",
                  passive->label, (unsigned long)fsize, (unsigned long)ccnt);
    esp_err_t err = esp_ota_begin(passive, fsize, &g_ota.handle);
    if (err != ESP_OK) {
        Serial.printf("[OTA] esp_ota_begin gagal: %s\n", esp_err_to_name(err));
        pub_ota_status(cid, "FAILED", "OFFERED", "tulis_flash_gagal", 0, ccnt, fw_target);
        cJSON_Delete(doc);
        return;
    }

    g_ota.active = true;
    pub_ota_status(cid, "DOWNLOADING", "OFFERED", nullptr, 0, ccnt, fw_target);
    cJSON_Delete(doc);
}

static void handle_ota_chunk(const char* payload, int len) {
    if (!g_ota.active || g_ota.failed) {
        return;
    }
    cJSON* doc = cJSON_ParseWithLength(payload, len);
    if (!doc) return;

    const cJSON* j_cid = cJSON_GetObjectItemCaseSensitive(doc, "campaign_id");
    const cJSON* j_seq = cJSON_GetObjectItemCaseSensitive(doc, "seq");
    const cJSON* j_data = cJSON_GetObjectItemCaseSensitive(doc, "data");
    const cJSON* j_csha = cJSON_GetObjectItemCaseSensitive(doc, "chunk_sha256");

    if (!cJSON_IsString(j_cid) || strcmp(j_cid->valuestring, g_ota.campaign_id) != 0 ||
        !cJSON_IsNumber(j_seq) || !cJSON_IsString(j_data) || !cJSON_IsString(j_csha)) {
        cJSON_Delete(doc);
        return;
    }

    int seq = (int)j_seq->valuedouble;
    if (seq < 0 || (uint32_t)seq >= g_ota.chunk_count) {
        cJSON_Delete(doc);
        return;
    }

    const char* b64 = j_data->valuestring;
    size_t b64_len = strlen(b64);
    uint8_t* raw = (uint8_t*)malloc(g_ota.chunk_size_byte + 64);
    if (!raw) {
        cJSON_Delete(doc);
        return;
    }
    size_t olen = 0;
    int rc = mbedtls_base64_decode(raw, g_ota.chunk_size_byte + 64, &olen, (const unsigned char*)b64, b64_len);
    bool hash_ok = false;
    bool write_ok = false;
    if (rc == 0 && olen > 0) {
        char sha_actual[65];
        sha256_hex_bytes(raw, olen, sha_actual);
        hash_ok = (strcasecmp(sha_actual, j_csha->valuestring) == 0);
        if (hash_ok) {
            uint32_t offset = (uint32_t)seq * g_ota.chunk_size_byte;
            esp_err_t werr = esp_ota_write_with_offset(g_ota.handle, raw, olen, offset);
            if (werr == ESP_OK) {
                write_ok = true;
                if (g_ota.bitmap[seq] == 0) {
                    g_ota.bitmap[seq] = 1;
                    g_ota.received_count++;
                }
            } else {
                Serial.printf("[OTA] write_with_offset seq=%d gagal: %s\n", seq, esp_err_to_name(werr));
            }
        }
    }
    free(raw);

    pub_ota_ack(g_ota.campaign_id, seq, write_ok, hash_ok);

    if (write_ok && g_ota.received_count % 50 == 0) {
        pub_ota_status(g_ota.campaign_id, "DOWNLOADING", "DOWNLOADING", nullptr,
                       g_ota.received_count, g_ota.chunk_count, g_ota.fw_version);
    }

    if (write_ok && g_ota.received_count >= g_ota.chunk_count) {
        pub_ota_status(g_ota.campaign_id, "VERIFYING", "DOWNLOADING", nullptr,
                       g_ota.received_count, g_ota.chunk_count, g_ota.fw_version);

        bool full_ok = verify_partition_sha256(g_ota.passive_part, g_ota.fw_size_byte, g_ota.fw_sha256);
        if (!full_ok) {
            pub_ota_status(g_ota.campaign_id, "FAILED", "VERIFYING", "hash_tidak_cocok",
                           g_ota.received_count, g_ota.chunk_count, g_ota.fw_version);
            reset_ota_session(true);
            cJSON_Delete(doc);
            return;
        }

        esp_err_t eerr = esp_ota_end(g_ota.handle);
        g_ota.handle = 0;
        if (eerr != ESP_OK) {
            Serial.printf("[OTA] esp_ota_end gagal: %s\n", esp_err_to_name(eerr));
            pub_ota_status(g_ota.campaign_id, "FAILED", "VERIFYING", "hash_tidak_cocok",
                           g_ota.received_count, g_ota.chunk_count, g_ota.fw_version);
            reset_ota_session(false);
            cJSON_Delete(doc);
            return;
        }

        esp_err_t berr = esp_ota_set_boot_partition(g_ota.passive_part);
        if (berr != ESP_OK) {
            Serial.printf("[OTA] esp_ota_set_boot_partition gagal: %s\n", esp_err_to_name(berr));
            pub_ota_status(g_ota.campaign_id, "FAILED", "VERIFYING", "tulis_flash_gagal",
                           g_ota.received_count, g_ota.chunk_count, g_ota.fw_version);
            reset_ota_session(false);
            cJSON_Delete(doc);
            return;
        }

        prefs.putString("pend_cid", g_ota.campaign_id);
        prefs.putString("pend_ver", g_ota.fw_version);
        prefs.putUInt("pend_rx", g_ota.received_count);
        prefs.putUInt("pend_tot", g_ota.chunk_count);

        pub_ota_status(g_ota.campaign_id, "READY_TO_BOOT", "VERIFYING", nullptr,
                       g_ota.received_count, g_ota.chunk_count, g_ota.fw_version);
        pub_ota_status(g_ota.campaign_id, "REBOOTING", "READY_TO_BOOT", nullptr,
                       g_ota.received_count, g_ota.chunk_count, g_ota.fw_version);
        pub_state_online("offline", "shutdown");
        g_ota.active = false;
        g_pending_reboot = true;
        g_reboot_at_ms = millis() + 800;
    }

    cJSON_Delete(doc);
}

static bool run_boot_self_test() {
    // 1. Pembacaan perangkat keras: sensor suhu internal chip ESP32-S3
    float t_chip = 0.0f;
    bool hw_ok = false;
    if (g_tsens && temperature_sensor_get_celsius(g_tsens, &t_chip) == ESP_OK) {
        hw_ok = (t_chip > -10.0f && t_chip < 105.0f);
    }

    // 2. Inferensi vektor acuan tertanam harus konsisten memilih kelas 0 (etanol)
    int cls = -1;
    int64_t lat_us = 0;
    float probs[6];
    run_embedded_inference(&cls, &lat_us, probs);
    bool inf_ok = (cls == 0 && probs[0] > 0.50f);

    // 3. Koneksi Wi-Fi & MQTT aktif
    bool net_ok = (WiFi.status() == WL_CONNECTED && g_mqtt_connected);

#if FORCE_SELF_TEST_FAIL == 1
    bool force_fail = true;
#else
    bool force_fail = false;
#endif

    Serial.printf("[SELF_TEST] hw_ok=%d (t_chip=%.2fC) inf_ok=%d (cls=%d p0=%.3f) net_ok=%d force_fail=%d\n",
                  hw_ok ? 1 : 0, t_chip, inf_ok ? 1 : 0, cls, probs[0], net_ok ? 1 : 0, force_fail ? 1 : 0);
    return hw_ok && inf_ok && net_ok && !force_fail;
}

static void handle_post_connect_ota_and_boot() {
    if (g_boot_handled) return;
    g_boot_handled = true;

    const esp_partition_t* run = esp_ota_get_running_partition();
    esp_ota_img_states_t st = ESP_OTA_IMG_UNDEFINED;
    esp_err_t st_err = esp_ota_get_state_partition(run, &st);
    Serial.printf("[BOOT] partisi=%s fw=%s code=%d ota_state=%d err=%s\n",
                  run ? run->label : "-", FW_VERSION_STR, FW_VERSION_CODE, (int)st, esp_err_to_name(st_err));

    String pend_cid = prefs.getString("pend_cid", "");
    String pend_ver = prefs.getString("pend_ver", "");
    uint32_t pend_rx = prefs.getUInt("pend_rx", 0);
    uint32_t pend_tot = prefs.getUInt("pend_tot", 0);
    bool is_ota_candidate_boot = (st_err == ESP_OK && st == ESP_OTA_IMG_PENDING_VERIFY) ||
                                 (pend_cid.length() > 0 && pend_ver == FW_VERSION_STR && !prefs.getBool("rb_notice", false));

    if (is_ota_candidate_boot) {
        const char* cid = pend_cid.length() > 0 ? pend_cid.c_str() : "ota-unknown";
        pub_ota_status(cid, "SELF_TEST", "REBOOTING", nullptr, pend_rx, pend_tot, FW_VERSION_STR);
        if (run_boot_self_test()) {
            esp_err_t cerr = esp_ota_mark_app_valid_cancel_rollback();
            Serial.printf("[OTA] Confirm app valid err=%s\n", esp_err_to_name(cerr));
            pub_ota_status(cid, "CONFIRMED", "SELF_TEST", nullptr, pend_rx, pend_tot, FW_VERSION_STR);
            prefs.remove("pend_cid");
            prefs.remove("pend_ver");
            prefs.remove("pend_rx");
            prefs.remove("pend_tot");
            pub_state_online("online", "boot");
        } else {
            pub_ota_status(cid, "ROLLED_BACK", "SELF_TEST", "self_test_gagal", pend_rx, pend_tot, FW_VERSION_STR);
            prefs.putBool("rb_notice", true);
            g_pending_rollback_reboot = true;
            g_reboot_at_ms = millis() + 1000;
        }
    } else {
        pub_state_online("online", "boot");
        if (prefs.getBool("rb_notice", false) && pend_cid.length() > 0) {
            Serial.printf("[OTA] Rollback kembali ke firmware aman %s (slot=%s) untuk %s\n",
                          FW_VERSION_STR, g_slot_aktif, pend_cid.c_str());
            pub_ota_status(pend_cid.c_str(), "ROLLED_BACK", "SELF_TEST", "rollback_selesai",
                           pend_rx, pend_tot, FW_VERSION_STR);
            prefs.putBool("rb_notice", false);
            prefs.remove("pend_cid");
            prefs.remove("pend_ver");
            prefs.remove("pend_rx");
            prefs.remove("pend_tot");
        }
    }
}

static void dispatch_complete_mqtt(const char* topic, const char* data, int len) {
    char t_offer[160], t_chunk[160];
    make_topic(t_offer, sizeof(t_offer), "ota/offer");
    make_topic(t_chunk, sizeof(t_chunk), "ota/chunk");
    if (strcmp(topic, t_offer) == 0) {
        handle_ota_offer(data, len);
    } else if (strcmp(topic, t_chunk) == 0) {
        handle_ota_chunk(data, len);
    }
}

static void mqtt_event_handler(void* handler_args, esp_event_base_t base, int32_t event_id, void* event_data) {
    esp_mqtt_event_handle_t ev = (esp_mqtt_event_handle_t)event_data;
    switch ((esp_mqtt_event_id_t)event_id) {
        case MQTT_EVENT_CONNECTED: {
            g_mqtt_connected = true;
            Serial.println("[MQTT] Terhubung ke broker Mosquitto!");
            char t_offer[160], t_chunk[160];
            make_topic(t_offer, sizeof(t_offer), "ota/offer");
            make_topic(t_chunk, sizeof(t_chunk), "ota/chunk");
            esp_mqtt_client_subscribe(ev->client, t_offer, 1);
            esp_mqtt_client_subscribe(ev->client, t_chunk, 1);
            if (!g_boot_handled) {
                handle_post_connect_ota_and_boot();
            } else {
                g_reconnect_count++;
                pub_state_online("online", "reconnect");
            }
            break;
        }
        case MQTT_EVENT_DISCONNECTED:
            g_mqtt_connected = false;
            Serial.println("[MQTT] Terputus dari broker");
            break;
        case MQTT_EVENT_DATA: {
            if (ev->current_data_offset == 0) {
                if (g_rx_buf) {
                    free(g_rx_buf);
                    g_rx_buf = nullptr;
                }
                int tlen = (ev->topic_len < (int)sizeof(g_rx_topic) - 1) ? ev->topic_len : ((int)sizeof(g_rx_topic) - 1);
                if (ev->topic && tlen > 0) {
                    memcpy(g_rx_topic, ev->topic, tlen);
                    g_rx_topic[tlen] = '\0';
                } else {
                    g_rx_topic[0] = '\0';
                }
                if (ev->data_len >= ev->total_data_len) {
                    dispatch_complete_mqtt(g_rx_topic, ev->data, ev->data_len);
                    break;
                }
                g_rx_total = ev->total_data_len;
                g_rx_len = 0;
                g_rx_buf = (char*)malloc((size_t)g_rx_total + 1);
            }
            if (g_rx_buf && ev->current_data_offset + ev->data_len <= g_rx_total) {
                memcpy(g_rx_buf + ev->current_data_offset, ev->data, ev->data_len);
                g_rx_len = ev->current_data_offset + ev->data_len;
                if (g_rx_len >= g_rx_total) {
                    g_rx_buf[g_rx_total] = '\0';
                    dispatch_complete_mqtt(g_rx_topic, g_rx_buf, g_rx_total);
                    free(g_rx_buf);
                    g_rx_buf = nullptr;
                }
            }
            break;
        }
        case MQTT_EVENT_ERROR:
            Serial.println("[MQTT] MQTT_EVENT_ERROR");
            break;
        default:
            break;
    }
}

static void start_sntp_and_wait() {
    if (!g_sntp_started) {
        setenv("TZ", "UTC0", 1);
        tzset();
        esp_sntp_setoperatingmode(SNTP_OPMODE_POLL);
        esp_sntp_setservername(0, "pool.ntp.org");
        esp_sntp_setservername(1, "time.google.com");
        esp_sntp_init();
        g_sntp_started = true;
    }
    Serial.print("[SNTP] Menunggu sinkronisasi waktu UTC");
    for (int i = 0; i < 16; i++) {
        time_t now = time(nullptr);
        if (now >= 1700000000L) {
            char ts[32];
            get_iso_ts(ts, sizeof(ts));
            Serial.printf("\n[SNTP] Tersinkron: %s\n", ts);
            return;
        }
        delay(500);
        Serial.print(".");
    }
    Serial.println("\n[SNTP] Belum sinkron dalam 8 detik, lanjut dengan ts_sync=false");
}

static void setup_mqtt() {
    static char lwt_topic[160];
    static char lwt_msg[384];
    make_topic(lwt_topic, sizeof(lwt_topic), "state/online");

    char msg_id[96];
    snprintf(msg_id, sizeof(msg_id), "%s-b%lu-lwt", DEVICE_ID, (unsigned long)g_boot_count);
    snprintf(lwt_msg, sizeof(lwt_msg),
             "{\"schema_version\":\"1.0\",\"device_id\":\"%s\",\"msg_id\":\"%s\","
             "\"ts\":\"1970-01-01T00:00:00Z\",\"ts_sync\":false,\"uptime_ms\":0,"
             "\"fw_version\":\"%s\",\"mode\":\"replay\",\"synthetic\":false,"
             "\"status\":\"offline\",\"alasan\":\"will\",\"slot_aktif\":\"%s\"}",
             DEVICE_ID, msg_id, FW_VERSION_STR, g_slot_aktif);

    esp_mqtt_client_config_t cfg = {};
    cfg.broker.address.uri = MQTT_BROKER_URI;
    cfg.credentials.client_id = DEVICE_ID;
    cfg.credentials.username = DEVICE_ID;
    cfg.credentials.authentication.password = DEVICE_PASS;
    cfg.session.keepalive = 20;
    cfg.session.disable_clean_session = true;
    cfg.session.last_will.topic = lwt_topic;
    cfg.session.last_will.msg = lwt_msg;
    cfg.session.last_will.msg_len = (int)strlen(lwt_msg);
    cfg.session.last_will.qos = 1;
    cfg.session.last_will.retain = 1;
    cfg.network.reconnect_timeout_ms = 3000;
    cfg.buffer.size = 8192;
    cfg.buffer.out_size = 4096;
    cfg.task.stack_size = 12288;

    g_mqtt = esp_mqtt_client_init(&cfg);
    esp_mqtt_client_register_event(g_mqtt, MQTT_EVENT_ANY, mqtt_event_handler, nullptr);
    esp_mqtt_client_start(g_mqtt);
}

void setup() {
    Serial.begin(115200);
    delay(400);

    prefs.begin("iot5c", false);
    g_boot_count = prefs.getUInt("boot_cnt", 0) + 1;
    prefs.putUInt("boot_cnt", g_boot_count);

    detect_slots();
    strlcpy(g_reset_reason, reset_reason_str(esp_reset_reason()), sizeof(g_reset_reason));

    temperature_sensor_config_t tcfg = TEMPERATURE_SENSOR_CONFIG_DEFAULT(-10, 80);
    if (temperature_sensor_install(&tcfg, &g_tsens) == ESP_OK) {
        temperature_sensor_enable(g_tsens);
    }

    Serial.printf("\n=== ESP32-S3 Platform 5C Node | device=%s fw=%s (%d) slot=%s boot=%lu reset=%s ===\n",
                  DEVICE_ID, FW_VERSION_STR, FW_VERSION_CODE, g_slot_aktif,
                  (unsigned long)g_boot_count, g_reset_reason);

    WiFi.mode(WIFI_STA);
    WiFi.begin(WIFI_SSID, WIFI_PASS);
    Serial.printf("[WIFI] Menyambung ke %s", WIFI_SSID);
    uint32_t wstart = millis();
    while (WiFi.status() != WL_CONNECTED && millis() - wstart < 25000) {
        delay(500);
        Serial.print(".");
    }
    if (WiFi.status() == WL_CONNECTED) {
        Serial.printf("\n[WIFI] Terhubung! IP=%s RSSI=%d dBm\n",
                      WiFi.localIP().toString().c_str(), WiFi.RSSI());
        start_sntp_and_wait();
        setup_mqtt();
    } else {
        Serial.println("\n[WIFI] Gagal tersambung (cek SSID/2.4GHz); coba ulang di loop");
    }
}

void loop() {
    static uint64_t last_health_ms = 0;
    static uint64_t last_inf_ms = 0;
    static uint32_t sample_idx = 0;

    if (g_pending_rollback_reboot && millis() >= g_reboot_at_ms) {
        g_pending_rollback_reboot = false;
        Serial.println("[OTA] Memanggil esp_ota_mark_app_invalid_rollback_and_reboot()...");
        Serial.flush();
        esp_ota_mark_app_invalid_rollback_and_reboot();
        esp_restart();
    }

    if (g_pending_reboot && millis() >= g_reboot_at_ms) {
        g_pending_reboot = false;
        Serial.println("[OTA] Memanggil esp_restart() menuju slot baru...");
        Serial.flush();
        esp_restart();
    }

    if (g_ota.active && !g_ota.failed) {
        int64_t elapsed_s = (esp_timer_get_time() - g_ota.start_us) / 1000000LL;
        if (elapsed_s > g_ota.timeout_unduh_s) {
            pub_ota_status(g_ota.campaign_id, "FAILED", "DOWNLOADING", "unduh_tidak_lengkap",
                           g_ota.received_count, g_ota.chunk_count, g_ota.fw_version);
            reset_ota_session(true);
        }
    }

    if (WiFi.status() == WL_CONNECTED && g_mqtt == nullptr) {
        start_sntp_and_wait();
        setup_mqtt();
    }

    uint64_t now_ms = millis();
    if (g_mqtt_connected && !g_ota.active) {
        if (last_health_ms == 0 || now_ms - last_health_ms >= 15000) {
            last_health_ms = now_ms;
            pub_telemetry_health();
        }
        if (last_inf_ms == 0 || now_ms - last_inf_ms >= 10000) {
            last_inf_ms = now_ms;
            sample_idx++;
            pub_telemetry_inference(sample_idx);
        }
    }
    delay(20);
}
