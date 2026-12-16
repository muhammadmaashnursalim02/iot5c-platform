const $ = (id) => document.getElementById(id);

function esc(s) {
  return String(s ?? "")
    .replace(/&/g, "&amp;")
    .replace(/</g, "&lt;")
    .replace(/>/g, "&gt;")
    .replace(/"/g, "&quot;");
}

function fmtDurasi(detik) {
  const d = Number(detik ?? 0);
  if (d < 60) return `${d}d`;
  if (d < 3600) return `${Math.floor(d / 60)}m ${d % 60}d`;
  return `${Math.floor(d / 3600)}j ${Math.floor((d % 3600) / 60)}m`;
}

function fmtWaktu(iso) {
  if (!iso) return "-";
  try {
    return new Date(iso).toLocaleString("id-ID", { hour12: false });
  } catch {
    return esc(iso);
  }
}

function badgeKeadaan(k) {
  if (k === "online") return `<span class="badge-state st-online">DARING (online)</span>`;
  if (k === "offline_pemberitahuan") return `<span class="badge-state st-notify">LURING TERBERITAHU</span>`;
  return `<span class="badge-state st-lost">HILANG KONTAK</span>`;
}

function renderBarisKejadian(a) {
  const cls = a.tingkat === "kritis" || a.tingkat === "critical"
    ? "sev-crit"
    : (a.tingkat === "peringatan" || a.tingkat === "warning" ? "sev-warn" : "");
  return `
    <tr>
      <td>${fmtWaktu(a.waktu_terima)}</td>
      <td><strong>${esc(a.device_id)}</strong> ${a.synthetic ? '<span class="syn-tag">SYNTHETIC</span>' : ""}</td>
      <td class="${cls}">${esc(a.tingkat)}</td>
      <td><code>${esc(a.jenis)}</code></td>
      <td><code>${esc(a.muatan?.pesan || JSON.stringify(a.muatan))}</code></td>
    </tr>`;
}

function setupTabs() {
  const tabs = [
    ["tabMonitor", "panelMonitor", "monitor"],
    ["tabKesehatan", "panelKesehatan", "kesehatan"],
    ["tabOta", "panelOta", "ota"],
  ];
  function pilih(tId) {
    for (const [ot, op] of tabs) {
      const aktif = ot === tId;
      $(ot).setAttribute("aria-selected", aktif ? "true" : "false");
      $(op).hidden = !aktif;
    }
  }
  for (const [tId, , slug] of tabs) {
    $(tId).addEventListener("click", () => {
      pilih(tId);
      history.replaceState(null, "", `#${slug}`);
    });
  }
  const param = new URLSearchParams(location.search).get("tab") || location.hash.replace(/^#/, "");
  const match = tabs.find(([, , slug]) => slug === param);
  if (match) pilih(match[0]);
}

function setupTheme() {
  const saved = localStorage.getItem("iot5c_theme");
  if (saved === "light") document.body.classList.add("light-theme");
  $("btnTema").addEventListener("click", () => {
    document.body.classList.toggle("light-theme");
    localStorage.setItem("iot5c_theme", document.body.classList.contains("light-theme") ? "light" : "dark");
  });
}

async function muatRingkasan() {
  const incSyn = $("chkSynthetic").checked;
  const r = await fetch(`/api/ringkasan?include_synthetic=${incSyn}`, { cache: "no-store" });
  if (!r.ok) throw new Error(`HTTP ${r.status}`);
  const d = await r.json();

  $("statusKoneksi").textContent = "Terhubung ke PostgreSQL";
  $("statusKoneksi").className = "badge-state st-online";
  $("waktuServer").textContent = fmtWaktu(d.waktu_server);

  const devs = d.perangkat || [];
  const jOnline = devs.filter((x) => x.keadaan === "online").length;
  const jNotify = devs.filter((x) => x.keadaan === "offline_pemberitahuan").length;
  const jLost = devs.filter((x) => x.keadaan === "offline_hilang").length;
  $("kpiOnline").textContent = `${jOnline} / ${devs.length}`;
  $("kpiOfflineDetail").textContent = `${jNotify} pemberitahuan, ${jLost} hilang kontak`;

  const tot = d.penghitung?.total || { diterima: 0, ditolak: 0, duplikat: 0 };
  const laju = d.laju || {
    jam_ini: { diterima: 0, ditolak: 0, duplikat: 0 },
    rata_per_jam_24j: { diterima: 0, ditolak: 0, duplikat: 0 },
  };
  const ji = laju.jam_ini || { diterima: 0, ditolak: 0, duplikat: 0 };
  const r24 = laju.rata_per_jam_24j || { diterima: 0, ditolak: 0, duplikat: 0 };
  const totJamIni = (ji.diterima || 0) + (ji.ditolak || 0) + (ji.duplikat || 0);
  const pctTolakJamIni = totJamIni > 0 ? ((ji.ditolak / totJamIni) * 100).toFixed(1) : "0.0";

  $("kpiDiterima").textContent = tot.diterima;
  $("kpiLajuTerima").textContent = `${ji.diterima}/jam (jam ini) · ${r24.diterima}/jam rata-rata 24j`;
  $("kpiDitolak").textContent = tot.ditolak;
  $("kpiRasioTolak").textContent = `${pctTolakJamIni}% rasio tolak (jam ini)`;
  $("kpiDuplikat").textContent = tot.duplikat;
  $("kpiLajuDuplikat").textContent = `${ji.duplikat}/jam (jam ini) · ${r24.duplikat}/jam rata-rata 24j`;

  const kj = d.kejadian || [];
  const kjAktif = kj.filter((a) => a.aktif === true);
  const otaList = d.ota_perangkat || [];
  const mandekN = otaList.filter((x) => x.mandek).length;
  $("kpiAlarm").textContent = kjAktif.length;
  $("kpiMandek").textContent = `${mandekN} OTA mandek`;
  $("catatanAlarmAktif").textContent =
    `Alarm aktif = tingkat peringatan/kritis dalam ${d.alarm_aktif_menit ?? 30} menit terakhir (ALARM_AKTIF_MENIT).`;

  // Perbarui dropdown filter perangkat D3 tanpa menghapus pilihan
  const selDev = $("filterDevInf");
  const curDev = selDev.value;
  const opts = [`<option value="">Semua Perangkat</option>`]
    .concat(devs.map((x) => `<option value="${esc(x.device_id)}">${esc(x.device_id)}</option>`));
  selDev.innerHTML = opts.join("");
  selDev.value = curDev;

  // D1 & D2
  $("tbodyPerangkat").innerHTML = devs.length
    ? devs.map((p) => `
      <tr>
        <td><strong>${esc(p.device_id)}</strong></td>
        <td>${badgeKeadaan(p.keadaan)}</td>
        <td><code>${esc(p.alasan_state)}</code></td>
        <td><code>${esc(p.fw_version)}</code></td>
        <td>${esc(p.slot_aktif)}</td>
        <td>${fmtWaktu(p.terakhir_terlihat)} (${fmtDurasi(p.detik_sejak_terlihat)} lalu)</td>
        <td>${esc(p.tenant || "-")}</td>
      </tr>`).join("")
    : `<tr><td colspan="7">Belum ada perangkat terdaftar.</td></tr>`;

  // D5: Penghitung
  const pDev = d.penghitung?.per_perangkat || [];
  $("tbodyPenghitung").innerHTML = pDev.length
    ? pDev.map((c) => `
      <tr>
        <td><strong>${esc(c.device_id)}</strong></td>
        <td>${c.diterima}</td>
        <td>${c.ditolak}</td>
        <td>${c.duplikat}</td>
        <td>${fmtWaktu(c.jam_terakhir)}</td>
      </tr>`).join("")
    : `<tr><td colspan="5">Belum ada penghitung.</td></tr>`;

  // D5: Laju per jam (24 jam terakhir)
  const lJam = d.laju_per_jam || [];
  $("tbodyLaju").innerHTML = lJam.length
    ? lJam.map((b) => {
      const totB = (b.diterima || 0) + (b.ditolak || 0) + (b.duplikat || 0);
      const pctB = totB > 0 ? ((b.ditolak / totB) * 100).toFixed(1) : "0.0";
      return `
        <tr>
          <td>${fmtWaktu(b.jam)}</td>
          <td>${b.diterima}</td>
          <td>${b.ditolak}</td>
          <td>${b.duplikat}</td>
          <td>${pctB}%</td>
        </tr>`;
    }).join("")
    : `<tr><td colspan="5">Belum ada data laju per jam.</td></tr>`;

  // D5: Surat Mati
  const sm = d.surat_mati || [];
  $("tbodySuratMati").innerHTML = sm.length
    ? sm.map((s) => `
      <tr>
        <td>${s.id}</td>
        <td>${fmtWaktu(s.waktu_terima)}</td>
        <td><code>${esc(s.topik)}</code></td>
        <td><code>${esc(s.alasan)}</code></td>
        <td><code>${esc(s.versi_skema)}</code></td>
        <td><code>${esc(s.cuplikan)}</code></td>
      </tr>`).join("")
    : `<tr><td colspan="6">Tidak ada surat mati.</td></tr>`;

  // D6: Alarm aktif & riwayat
  $("tbodyAlarmAktif").innerHTML = kjAktif.length
    ? kjAktif.map(renderBarisKejadian).join("")
    : `<tr><td colspan="5">Tidak ada alarm aktif.</td></tr>`;

  $("tbodyAlarm").innerHTML = kj.length
    ? kj.map(renderBarisKejadian).join("")
    : `<tr><td colspan="5">Tidak ada alarm tercatat.</td></tr>`;

  // D4: Kemajuan OTA
  $("tbodyOtaStatus").innerHTML = otaList.length
    ? otaList.map((o) => `
      <tr>
        <td><code>${esc(o.campaign_id || ("#" + o.kampanye_id))}</code></td>
        <td><code>${esc(o.versi)}</code></td>
        <td><strong>${esc(o.device_id)}</strong></td>
        <td><span class="badge-state st-ota">${esc(o.keadaan)}</span></td>
        <td>${o.potongan_diterima} / ${o.jumlah_potongan}</td>
        <td>${fmtDurasi(o.lama_keadaan_detik)}</td>
        <td>${o.mandek ? '<span class="badge-state st-mandek">MANDEK</span>' : "Normal"}</td>
        <td><code>${esc(o.alasan_gagal || "-")}</code></td>
      </tr>`).join("")
    : `<tr><td colspan="8">Belum ada kampanye OTA.</td></tr>`;
}

async function muatInferensi() {
  const dev = $("filterDevInf").value;
  const rentang = $("filterRentang").value;
  const incSyn = $("chkSynthetic").checked;
  const q = new URLSearchParams({
    device_id: dev,
    rentang,
    include_synthetic: String(incSyn),
    limit: "150",
  });
  const r = await fetch(`/api/inferensi?${q}`, { cache: "no-store" });
  if (!r.ok) return;
  const d = await r.json();
  const rows = d.rows || [];

  $("captionInferensi").textContent = `${rows.length} titik inferensi (${rentang}${incSyn ? ", termasuk synthetic" : ", hanya data nyata"})`;
  renderSvgInferensi(rows);

  const terbalik = [...rows].reverse().slice(0, 50);
  $("tbodyInferensi").innerHTML = terbalik.length
    ? terbalik.map((x) => {
      const skorNilai = (Array.isArray(x.skor) && x.skor.length)
        ? JSON.stringify(x.skor)
        : (typeof x.nilai === "number" && Number.isFinite(x.nilai)
          ? `${x.nilai}${x.nilai_satuan ? " " + x.nilai_satuan : ""}`
          : "-");
      return `
        <tr>
          <td>${fmtWaktu(x.waktu_terima)}</td>
          <td><strong>${esc(x.device_id)}</strong></td>
          <td><code>${esc(x.model_id || "-")}</code></td>
          <td><strong>${esc(x.label || "-")}</strong></td>
          <td><code>${esc(skorNilai)}</code></td>
          <td>${x.latensi_inferensi_us ?? "-"}</td>
          <td><code>${esc(x.fw_version)}</code></td>
          <td>${esc(x.mode)} ${x.synthetic ? '<span class="syn-tag">SYNTHETIC</span>' : ""}</td>
        </tr>`;
    }).join("")
    : `<tr><td colspan="8">Belum ada data inferensi pada rentang ini.</td></tr>`;
}

function renderSvgInferensi(rows) {
  const svg = $("svgInferensi");
  const W = 900, H = 220, PAD_L = 54, PAD_R = 24, PAD_T = 34, PAD_B = 28;
  if (!rows.length) {
    svg.innerHTML = `<text x="450" y="110" text-anchor="middle" fill="#a1a1aa" font-size="13">Belum ada titik inferensi pada filter terpilih</text>`;
    return;
  }
  const hasSkor = rows.some((r) => Array.isArray(r.skor) && r.skor.length > 0);
  const regNums = rows
    .map((r) => (typeof r.nilai === "number" && Number.isFinite(r.nilai) ? r.nilai : null));
  const regOnly = !hasSkor && regNums.some((v) => v !== null);

  const lats = rows.map((r) => Number(r.latensi_inferensi_us || 0));
  const maxLat = Math.max(100, ...lats);
  const dx = rows.length > 1 ? (W - PAD_L - PAD_R) / (rows.length - 1) : 0;
  const plotH = H - PAD_T - PAD_B;

  let yTopLabel = "1.0", yMidLabel = "0.5", yBotLabel = "0.0";
  let legendaUtama = "Skor Maks (0..1)";
  let ptsUtama = "";

  if (regOnly) {
    const validVals = regNums.filter((v) => v !== null);
    let minV = Math.min(...validVals);
    let maxV = Math.max(...validVals);
    if (minV === maxV) {
      minV -= 1;
      maxV += 1;
    }
    const span = maxV - minV;
    const midV = (minV + maxV) / 2;
    yTopLabel = maxV.toFixed(2);
    yMidLabel = midV.toFixed(2);
    yBotLabel = minV.toFixed(2);
    const satuan = rows.find((r) => r.nilai_satuan)?.nilai_satuan || "satuan";
    legendaUtama = `Nilai (${esc(satuan)})`;
    ptsUtama = rows
      .map((r, i) => {
        if (typeof r.nilai !== "number" || !Number.isFinite(r.nilai)) return null;
        const x = PAD_L + i * dx;
        const y = H - PAD_B - ((r.nilai - minV) / span) * plotH;
        return `${x.toFixed(1)},${y.toFixed(1)}`;
      })
      .filter(Boolean)
      .join(" ");
  } else {
    const vals = rows.map((r) => {
      if (Array.isArray(r.skor) && r.skor.length) return Math.max(...r.skor.map(Number));
      return 0;
    });
    ptsUtama = vals.map((v, i) => {
      const x = PAD_L + i * dx;
      const y = H - PAD_B - Math.min(1, Math.max(0, v)) * plotH;
      return `${x.toFixed(1)},${y.toFixed(1)}`;
    }).join(" ");
  }

  const ptsLat = lats.map((v, i) => {
    const x = PAD_L + i * dx;
    const y = H - PAD_B - (v / maxLat) * plotH;
    return `${x.toFixed(1)},${y.toFixed(1)}`;
  }).join(" ");

  const tAwal = fmtWaktu(rows[0].waktu_terima);
  const tAkhir = fmtWaktu(rows[rows.length - 1].waktu_terima);

  svg.innerHTML = `
    <line x1="${PAD_L}" y1="${PAD_T}" x2="${W - PAD_R}" y2="${PAD_T}" stroke="#27272a" stroke-dasharray="2 3" />
    <line x1="${PAD_L}" y1="${PAD_T + plotH / 2}" x2="${W - PAD_R}" y2="${PAD_T + plotH / 2}" stroke="#27272a" stroke-dasharray="2 3" />
    <line x1="${PAD_L}" y1="${H - PAD_B}" x2="${W - PAD_R}" y2="${H - PAD_B}" stroke="#3f3f46" />
    <line x1="${PAD_L}" y1="${PAD_T}" x2="${PAD_L}" y2="${H - PAD_B}" stroke="#3f3f46" />
    <text x="${PAD_L - 8}" y="${PAD_T + 4}" text-anchor="end" fill="#a1a1aa" font-size="10">${yTopLabel}</text>
    <text x="${PAD_L - 8}" y="${PAD_T + plotH / 2 + 4}" text-anchor="end" fill="#a1a1aa" font-size="10">${yMidLabel}</text>
    <text x="${PAD_L - 8}" y="${H - PAD_B}" text-anchor="end" fill="#a1a1aa" font-size="10">${yBotLabel}</text>
    <text x="${PAD_L}" y="${H - 8}" text-anchor="start" fill="#a1a1aa" font-size="10">${esc(tAwal)}</text>
    <text x="${W - PAD_R}" y="${H - 8}" text-anchor="end" fill="#a1a1aa" font-size="10">${esc(tAkhir)}</text>
    <polyline fill="none" stroke="#34d399" stroke-width="2" points="${ptsUtama}" />
    <polyline fill="none" stroke="#60a5fa" stroke-width="1.5" stroke-dasharray="4 3" points="${ptsLat}" />
    <line x1="${PAD_L}" y1="16" x2="${PAD_L + 22}" y2="16" stroke="#34d399" stroke-width="2.5" />
    <text x="${PAD_L + 28}" y="20" fill="#34d399" font-size="11">${legendaUtama}</text>
    <line x1="${PAD_L + 170}" y1="16" x2="${PAD_L + 192}" y2="16" stroke="#60a5fa" stroke-width="2" stroke-dasharray="4 3" />
    <text x="${PAD_L + 198}" y="20" fill="#60a5fa" font-size="11">Latensi Inferensi (maks ${maxLat} µs)</text>
  `;
}

async function muatRegistriOta() {
  const r = await fetch("/api/ota/registri", { cache: "no-store" });
  if (!r.ok) return;
  const d = await r.json();
  const fws = d.firmware || [];
  $("selOtaVersi").innerHTML = fws.length
    ? fws.map((f) => `<option value="${esc(f.versi)}">${esc(f.versi)} (${f.ukuran} B, ${f.sha256.slice(0, 8)}...)</option>`).join("")
    : `<option value="">Belum ada firmware diunggah</option>`;
}

function setupForms() {
  $("formUnggahOta").addEventListener("submit", async (e) => {
    e.preventDefault();
    const versi = $("inpOtaVersi").value.trim();
    const vcRaw = $("inpOtaVersionCode").value.trim();
    const catatan = $("inpOtaCatatan").value.trim();
    const file = $("inpOtaFile").files[0];
    if (!versi || !file) return;
    const buf = await file.arrayBuffer();
    const bytes = new Uint8Array(buf);
    let bin = "";
    for (let i = 0; i < bytes.length; i++) bin += String.fromCharCode(bytes[i]);
    const data_b64 = btoa(bin);
    const payload = { versi, catatan, data_b64 };
    if (vcRaw) payload.fw_version_code = Number(vcRaw);
    $("msgUnggahOta").textContent = "Mengunggah...";
    const r = await fetch("/api/ota/unggah", {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify(payload),
    });
    const j = await r.json();
    $("msgUnggahOta").textContent = r.ok
      ? `Terunggah: ${j.versi} (code=${j.fw_version_code}, ${j.ukuran} B, SHA256=${j.sha256.slice(0, 12)}...)`
      : `Gagal: ${j.error}`;
    await muatRegistriOta();
  });

  $("formKampanyeOta").addEventListener("submit", async (e) => {
    e.preventDefault();
    const versi = $("selOtaVersi").value;
    const device_ids = $("inpOtaDevices").value.split(",").map((s) => s.trim()).filter(Boolean);
    const ukuran_potongan = Number($("inpOtaChunkSize").value || 1024);
    const allow_downgrade = $("chkAllowDowngrade").checked;
    $("msgKampanyeOta").textContent = "Menerbitkan manifes & potongan via MQTT...";
    const r = await fetch("/api/ota/kampanye", {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({ versi, device_ids, ukuran_potongan, allow_downgrade }),
    });
    const j = await r.json();
    $("msgKampanyeOta").textContent = r.ok
      ? `Kampanye ${j.campaign_id} (${j.versi}, ${j.jumlah_potongan} potongan) diluncurkan.`
      : `Gagal: ${j.error}`;
    await muatSemua();
  });
}

async function muatSemua() {
  try {
    await Promise.all([muatRingkasan(), muatInferensi(), muatRegistriOta()]);
  } catch (err) {
    $("statusKoneksi").textContent = `Terputus: ${err.message}`;
    $("statusKoneksi").className = "badge-state st-lost";
  }
}

document.addEventListener("DOMContentLoaded", () => {
  setupTabs();
  setupTheme();
  setupForms();
  $("btnRefresh").addEventListener("click", muatSemua);
  $("chkSynthetic").addEventListener("change", muatSemua);
  $("filterDevInf").addEventListener("change", muatInferensi);
  $("filterRentang").addEventListener("change", muatInferensi);
  muatSemua();
  setInterval(muatSemua, 4000);
});
