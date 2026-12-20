# Panduan Pengujian Manual Platform IoT Kelas 5C (Mandiri Tanpa AI)

Panduan ini berisi langkah siap salin-tempel di **Windows PowerShell** dan **Browser** agar seluruh pemeriksaan sistem, uji integrasi `I1`–`I6`, uji OTA `ota-ack-window-v6`, pengumpulan bukti, kompilasi laporan PDF, dan `git push` dapat dijalankan sendiri kapan saja.

---

## Ringkasan Alamat & Prasyarat

| Komponen | Nilai |
|---|---|
| **Dasbor Web (`D1`–`D6`)** | `https://iot5c-platform-production.up.railway.app` |
| **Broker MQTT Publik** | `roundhouse.proxy.rlwy.net:43571` *(TCP biasa, tenant `uji`)* |
| **Folder Proyek Aktif** | `D:\KULIAH\MATERI\S5\IoT\Project` |
| **Python Lokal** | `C:\Python314\python.exe` |
| **Versi Peladen OTA Aktif** | `ota-ack-window-v6` (`jendela_ack` default `4`) |
| **ID Perangkat** | `g00-b01` *(papan 5C)* · `g00-b02` *(papan 1 5A)* · `g00-b03` *(papan 2 5A)* |

> **Catatan Penting:** Jangan pernah menaruh sandi broker/Wi-Fi/database ke file `.md`, skrip `.py`, atau commit Git.

---

## Bagian 1 — Cek Kesehatan Sistem & Status Live

### 1A. Lewat Browser
1. Buka `https://iot5c-platform-production.up.railway.app`.
2. Pastikan keenam panel tampil normal:
   - **`D1` (Armada):** cek `g00-b01` / `g00-b02` status `online` atau `offline_hilang`, `alasan_state`, dan `slot_aktif`.
   - **`D2` (Telemetri & Versi):** cek `fw_version`, `mode` (`live` vs `replay`), dan grafik terbaru.
   - **`D3` (Alarm & Anomali):** pastikan tidak ada galat tak terduga.
   - **`D4` (OTA & Registri):** cek versi peladen dan riwayat kampanye.
   - **`D5` (Kualitas Data / `surat_mati`):** target `surat_mati = 0`.
   - **`D6` (Reliabilitas / Audit):** cek penghitung `diterima`, `ditolak`, `duplikat`.

### 1B. Lewat PowerShell (Siap Salin-Tempel)
```powershell
$BASE = "https://iot5c-platform-production.up.railway.app"

# 1. Cek server hidup
Invoke-RestMethod "$BASE/healthz"

# 2. Cek versi server OTA
(Invoke-RestMethod "$BASE/api/ota/registri").versi_server

# 3. Cek penghitung pesan & jumlah surat_mati
$rk = Invoke-RestMethod "$BASE/api/ringkasan"
$rk.penghitung | Format-List
"surat_mati = $($rk.surat_mati.Count)"

# 4. Cek status g00-b01 dan g00-b02
$rk.perangkat | Select-Object device_id, keadaan, alasan_state, fw_version, slot_aktif, mode, jumlah_pesan | Format-Table -AutoSize
```

**Patokan data terakhir (20 Des 2026, pasca `ota-000020`):**
- `diterima` `44.548` (`g00-b01`: `10.059`, `g00-b02`: `34.489`)
- `ditolak` `0` · `duplikat` `3.291` · `surat_mati` `0`

---

## Bagian 2 — Pengujian `I1`, `I2`, `I5`, `I6` (Tanpa OTA)

1. **`I1` (Uji Muatan Perdana 5A):**
   - Pastikan `g00-b02` berstatus `online` di Panel `D1`.
   - Cek dari PowerShell:
     ```powershell
     $rk = Invoke-RestMethod "https://iot5c-platform-production.up.railway.app/api/ringkasan"
     $rk.perangkat | Where-Object { $_.device_id -eq "g00-b02" } | Format-List
     "surat_mati = $($rk.surat_mati.Count)"
     ```
   - **Lulus bila:** `ditolak = 0`, `surat_mati = 0`, `keadaan = online`, dan `mode = "live"` (bila sensor nyata sudah tersambung). Jika masih `"replay"`, catat jujur sebagai `PARSIAL (mode replay)`.
2. **`I2` (Telemetri Kontinu `≥ 30 menit` + `T-STA-03`):**
   - Catat `jumlah_pesan` awal, tunggu ≥ 30 menit sambil papan `g00-b02` (dan idealnya `g00-b03` dengan firmware identik) mengirim `mode="live", synthetic=false, ts_sync=true`, lalu catat `jumlah_pesan` akhir dan selisih waktu.
3. **`I6` (Ketahanan LWT & Reconnect):**
   - Cabut daya / matikan hotspot Wi-Fi papan selama ~30 detik → pastikan di `D1` status berubah menjadi `offline_hilang` (`alasan_state = will`).
   - Nyalakan kembali (tanpa menekan RST) → pastikan kembali `online` (`alasan_state = reconnect`) dan antrean QoS 1 pulih tanpa duplikasi baris di database (`ditolak = 0`, `surat_mati = 0`).
4. **`I5` (Audit & Pembangkitan Laporan Otomatis):**
   - Setelah seluruh uji selesai, jalankan `laporan_otomatis/jalankan.sh` (bila Bash/WSL & koneksi DB siap) — lihat Bagian 6.

---

## Bagian 3 — Pengujian OTA `I3` & `I4` lewat Web Dasbor (`D4`)

Cara termudah tanpa terminal:

1. **Pastikan perangkat target `online` di Panel `D1`.**
   - *Catatan:* jika firmware 5A **belum** memperbaiki bug reconnect (lihat [`../kontrak/ketentuan_program_firmware_5a.md`](../kontrak/ketentuan_program_firmware_5a.md)), minta tim 5A menekan tombol **RST** tepat sebelum langkah 3 agar `alasan_state = boot`.
2. **Buka Panel `D4` → Unggah Firmware `.bin`:**
   - Pilih file `.bin` (mis. `iot5-p3-d3_v1.0.1.bin`).
   - Isi `versi` (mis. `1.0.1`) dan `fw_version_code` (mis. `10001`).
   - Klik **Unggah**, lalu pastikan SHA-256 yang tampil cocok dengan hash lokal:
     ```powershell
     Get-FileHash "C:\path\ke\firmware.bin" -Algorithm SHA256
     ```
3. **Buat Kampanye OTA sesuai profil di bawah:**

| Profil | Tujuan Uji | `jendela_ack` | `jeda_ms` | `ukuran_potongan` | `timeout_unduh_s` | `tunggu_siap_detik` | `allow_downgrade` | Target Hasil Akhir |
|---|---|---:|---:|---:|---:|---:|---|---|
| **A — Normal (`I3`)** | Upgrade sukses standar `v6` | `4` | `25` | `1024` | `900` | `30` | `false` | **`CONFIRMED`** (`fw_version` & `slot_aktif` berubah) |
| **B — Ekstra Aman (`I3`)** | *Stop-and-wait* untuk Wi-Fi lemah / flash lambat | `1` | `100` | `1024` | `1500` | `60` | `false` | **`CONFIRMED`** (lebih lambat, beban terendah) |
| **C — Anti-Downgrade (`I4`)** | Versi `fw_version_code` ≤ versi aktif | `4` | `25` | `1024` | `300` | `30` | `false` | **`FAILED`** (`versi_turun`, **`0` potongan terkirim**) |
| **D — Rollback (`I4`)** | Firmware `failtest` dengan `fw_version_code` lebih tinggi | `4` | `25` | `1024` | `900` | `30` | `false` | **`ROLLED_BACK`** (`100%` potongan, kembali ke slot lama) |

4. **Pantau Panel `D4` dan `D1` hingga status terminal (`CONFIRMED` / `ROLLED_BACK` / `FAILED`).**
   - Ambil screenshot saat selesai dan unduh `registri_firmware.csv` dari Panel `D4`.

---

## Bagian 4 — Pengujian OTA lewat Terminal (Skrip Python & PowerShell)

### 4A. Memakai Skrip Mandiri `alat\ota_runners\ota_manual_v6.py`
Buka PowerShell di folder proyek:
```powershell
cd D:\KULIAH\MATERI\S5\IoT\Project
$PY = "C:\Python314\python.exe"
```

1. **Profil A — Normal `I3` (`jendela_ack=4`):**
   ```powershell
   & $PY alat\ota_runners\ota_manual_v6.py `
     --bin "C:\path\ke\iot5-p3-d3_v1.0.1.bin" `
     --versi "1.0.1" --code 10001 --dev g00-b02 `
     --window 4 --jeda 25 --timeout-unduh 900 --tunggu-siap 30 `
     --log "hasil\bukti_uji_manual_I3_normal_$(Get-Date -Format yyyyMMdd).log"
   ```
   *(Tambahkan `--skip-upload` jika versi `1.0.1` sudah pernah diunggah sebelumnya.)*

2. **Profil B — Ekstra Aman / *Stop-and-Wait* (`jendela_ack=1`):**
   ```powershell
   & $PY alat\ota_runners\ota_manual_v6.py `
     --bin "C:\path\ke\iot5-p3-d3_v1.0.1.bin" `
     --versi "1.0.1" --code 10001 --dev g00-b02 `
     --skip-upload --window 1 --jeda 100 --timeout-unduh 1500 --tunggu-siap 60 `
     --log "hasil\bukti_uji_manual_I3_saw_$(Get-Date -Format yyyyMMdd).log"
   ```

3. **Profil C — Anti-Downgrade `I4`:**
   ```powershell
   & $PY alat\ota_runners\ota_manual_v6.py `
     --bin "C:\path\ke\firmware_versi_lama.bin" `
     --versi "1.0.0" --code 10000 --dev g00-b02 `
     --window 4 --jeda 25 --timeout-unduh 300 --tunggu-siap 30 `
     --log "hasil\bukti_uji_manual_I4_downgrade_$(Get-Date -Format yyyyMMdd).log"
   ```
   *(Harus berakhir **`FAILED`** dengan `alasan=versi_turun` dan `0` potongan terkirim.)*

4. **Profil D — Rollback `I4` (firmware `failtest`):**
   ```powershell
   & $PY alat\ota_runners\ota_manual_v6.py `
     --bin "C:\path\ke\firmware_v1.0.2_fail.bin" `
     --versi "1.0.2-fail" --code 10002 --dev g00-b02 `
     --window 4 --jeda 25 --timeout-unduh 900 --tunggu-siap 30 `
     --log "hasil\bukti_uji_manual_I4_rollback_$(Get-Date -Format yyyyMMdd).log"
   ```
   *(Harus berakhir **`ROLLED_BACK`** dan `slot_aktif` kembali ke slot semula.)*

### 4B. Perintah Murni PowerShell (Cek Progres Kampanye & Unduh Registri)
```powershell
$BASE = "https://iot5c-platform-production.up.railway.app"

# Lihat 5 kampanye OTA terbaru
(Invoke-RestMethod "$BASE/api/ringkasan").ota_perangkat |
  Select-Object -First 5 campaign_id, device_id, keadaan, potongan_diterima, alasan_gagal |
  Format-Table -AutoSize

# Unduh registri firmware JSON (atau CSV dari tombol di Panel D4)
Invoke-RestMethod "$BASE/api/ota/registri" | ConvertTo-Json -Depth 5 |
  Out-File -Encoding utf8 "hasil\registri_ota_$(Get-Date -Format yyyyMMdd).json"
```

---

## Bagian 5 — Tabel Diagnostik & Pemecahan Masalah Cepat

| Gejala | Penyebab Paling Mungkin | Tindakan Langsung |
|---|---|---|
| Tetap **`OFFERED 0/N`** > 60 dtk | Papan tidak berlangganan ulang `ota/offer` pascareconnect, atau *flag* OTA RAM terkunci. | Cek `alasan_state` di `D1`. Untuk tes sementara, tekan tombol **RST** di ESP32 tepat sebelum mulai. Perbaikan permanen: minta tim 5A menerapkan K1–K2 di `ketentuan_program_firmware_5a.md`. |
| Melaju lalu **`offline_hilang/will`** & mandek di tengah `DOWNLOADING` | Wi-Fi/TCP putus karena telemetri berkala berebut dengan tulis SPI flash, lalu papan tidak lanjut pascareconnect. | Coba **Profil B** (`jendela_ack=1`, `jeda_ms=100`). Jika masih putus & mandek, tim 5A wajib menerapkan K2–K4 (jeda telemetri, worker task, ACK duplikat). |
| Mandek di `4/N` atau kelipatan kecil | Firmware membuang potongan tanpa mengirim `ota/ack` (jendela `v6` penuh). | Pastikan setiap `ota/chunk` (termasuk duplikat) dibalas 1 `ota/ack`. |
| **`FAILED` / `versi_turun`** (`0` potongan) | `fw_version_code` ≤ versi yang sedang berjalan dan `allow_downgrade=false`. | **Normal** untuk uji anti-downgrade (Profil C). Untuk upgrade, naikkan `fw_version_code`. |
| **`FAILED` / `hash_tidak_cocok`** | File `.bin` rusak saat unggah atau offset tulis firmware salah. | Cek ulang `Get-FileHash -Algorithm SHA256` vs SHA-256 server; pastikan firmware menulis ke `seq * chunk_size_byte`. |
| **`ROLLED_BACK`** (`self_test_gagal`) | Firmware gagal salah satu syarat `SELF_TEST`. | **Normal & lulus** untuk uji rollback (Profil D). Jika tidak disengaja, cek log Serial Monitor syarat `SELF_TEST` mana yang gagal. |
| **`surat_mati > 0`** | Pesan JSON melanggar validasi `V1`–`V6` (ukuran > 4096 B, `schema_version != "1.0"`, atau `device_id` tidak cocok username). | Lihat detail alasan penolakan di Panel `D5` atau `(Invoke-RestMethod "$BASE/api/ringkasan").surat_mati`. |
| Dasbor Railway tidak merespons (502 / timeout) | Container `dasbor` sedang restart atau sleep. | Tunggu 20–30 detik lalu cek `/healthz`; bila tetap gagal, periksa tab Deploy Logs di dashboard Railway. |

---

## Bagian 6 — Simpan Bukti, Update Laporan PDF, dan Push Git Aman

### 6A. Daftar Bukti yang Disimpan di `hasil\`
- Log terminal skrip Python: `hasil\bukti_uji_manual_*.log`
- Ekspor registri OTA: `hasil\registri_firmware.csv` *(unduh dari Panel D4)* atau `hasil\registri_ota_*.json`
- Tangkapan layar Panel `D1`–`D6` *(simpan nama jelas, mis. `hasil\ss_D4_ota_I3_confirmed.png`)*

### 6B. Kompilasi Ulang Laporan PDF (`dok\laporan.pdf`)
1. Perbarui angka aktual yang berubah di `dok\laporan.tex` (bagian abstrak, tabel matriks integrasi `tab:matriks_integrasi`, paragraf hasil `I1`–`I6`, dan angka total pesan).
   - *Ingat aturan integritas akademik:* hanya tulis angka yang benar-benar tercatat di log/database; jika suatu uji masih `PARSIAL` atau `BELUM`, tulis apa adanya.
2. Kompilasi ulang dari Git Bash / WSL (sesuai toolchain proyek):
   ```bash
   cd /d/KULIAH/MATERI/S5/IoT/Project/dok
   bash kompilasi.sh
   ```
   Pastikan output menunjukkan `ERR=0` dan periksa jumlah halaman serta tampilan `dok\laporan.pdf`.
3. *(Opsional setelah DB integrasi lengkap)* jalankan laporan otomatis evaluasi:
   ```bash
   cd /d/KULIAH/MATERI/S5/IoT/Project
   bash laporan_otomatis/jalankan.sh
   ```

### 6C. Checklist `git commit` & `git push` Aman (`T-SEC-04`)
```powershell
cd D:\KULIAH\MATERI\S5\IoT\Project

# 1. Pastikan TIDAK ada file rahasia (.env, broker/passwd, secrets.h) yang muncul
git status -sb

# 2. Tambah hanya file yang diinginkan (jangan asal `git add -A` tanpa cek)
git add dok/ laporan_otomatis/ kontrak/ alat/ hasil/ STATUS-PROYEK.md

# 3. Periksa ulang tidak ada file sensitif ter-stage
git diff --cached --name-only

# 4. Commit dan push
git commit -m "docs: tambah bukti uji manual dan pembaruan laporan"
git push origin main
```

**Pantangan sebelum presentasi:** jangan hapus layanan Railway, jangan ubah sandi broker saat 5A sedang terhubung, dan jangan pernah meng-commit `.env`, `broker/passwd`, atau `secrets.h`.
