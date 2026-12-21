const $ = (id) => document.getElementById(id);

let lastRingkasan = null;
let lastInferensiRows = [];
let otaFilterMode = "all";
let pilihTabFn = null;

function esc(s) {
  return String(s ?? "")
    .replace(/&/g, "&amp;")
    .replace(/</g, "&lt;")
    .replace(/>/g, "&gt;")
    .replace(/"/g, "&quot;");
}

function fmtAngka(n) {
  return Number(n ?? 0).toLocaleString("en-US");
}

function fmtDurasi(detik) {
  const d = Math.max(0, Number(detik ?? 0));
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

function fmtWaktuPendek(iso) {
  if (!iso) return "-";
  try {
    const d = new Date(iso);
    const dd = String(d.getDate()).padStart(2, "0");
    const mm = String(d.getMonth() + 1).padStart(2, "0");
    const hh = String(d.getHours()).padStart(2, "0");
    const mi = String(d.getMinutes()).padStart(2, "0");
    const ss = String(d.getSeconds()).padStart(2, "0");
    return `${dd}/${mm} ${hh}:${mi}:${ss}`;
  } catch {
    return esc(iso);
  }
}

function fmtWaktuMenit(iso) {
  if (!iso) return "-";
  try {
    const d = new Date(iso);
    const dd = String(d.getDate()).padStart(2, "0");
    const mm = String(d.getMonth() + 1).padStart(2, "0");
    const hh = String(d.getHours()).padStart(2, "0");
    const mi = String(d.getMinutes()).padStart(2, "0");
    return `${dd}/${mm} ${hh}:${mi}`;
  } catch {
    return esc(iso);
  }
}

function fmtDeviceName(id) {
  const raw = String(id ?? "");
  const m = raw.match(/^[a-z0-9]+-([a-z]\d+)$/i);
  if (m) return `Node ${m[1].toUpperCase()}`;
  return raw || "Perangkat";
}

function fmtShortNode(id) {
  const raw = String(id ?? "");
  const m = raw.match(/([a-z]\d+)$/i);
  return m ? m[1].toUpperCase() : raw;
}

function fmtCampaignId(id, prefix = "OTA") {
  const raw = String(id ?? "");
  const m = raw.match(/(\d+)$/);
  if (m) return `${prefix} #${Number(m[1])}`;
  return raw || `${prefix}`;
}

function fmtVersionLabel(ver) {
  const v = String(ver ?? "").trim();
  if (!v) return "-";
  const clean = v.startsWith("v") ? v : `v${v}`;
  return clean.replace(/-uji$/i, " (Uji)").replace(/-hw$/i, "").replace(/-failtest$/i, " (Uji)");
}

function fmtStateDevice(k) {
  if (k === "online") return { label: "DARING", cls: "pill-green", dot: "st-online" };
  if (k === "offline_pemberitahuan") return { label: "TERBERITAHU", cls: "pill-amber", dot: "st-notify" };
  return { label: "HILANG KONTAK", cls: "pill-red", dot: "st-lost" };
}

function fmtAlasanState(alasan) {
  const map = {
    boot: "Aktif",
    shutdown: "Dimatikan",
    will: "Terputus",
    lwt: "Terputus",
  };
  return map[String(alasan || "").toLowerCase()] || (alasan ? String(alasan) : "Siaga");
}

function fmtOtaState(state) {
  const s = String(state ?? "").toUpperCase();
  const map = {
    CONFIRMED: { label: "Selesai", cls: "pill-green" },
    ROLLED_BACK: { label: "Rollback", cls: "pill-amber" },
    FAILED: { label: "Gagal", cls: "pill-red" },
    READY_TO_BOOT: { label: "Siap Boot", cls: "pill-indigo" },
    OFFERED: { label: "Ditawarkan", cls: "pill-indigo" },
    DOWNLOADING: { label: "Mengunduh", cls: "pill-indigo" },
    VERIFIED: { label: "Terverifikasi", cls: "pill-indigo" },
  };
  return map[s] || { label: s || "Proses", cls: "pill-neutral" };
}

function fmtReason(code) {
  if (!code || code === "-") return "Tidak ada";
  const c = String(code).trim();
  const map = {
    skema_tidak_valid: "Format skema salah",
    timestamp_miring: "Waktu tidak sinkron",
    rentang_nilai: "Nilai di luar batas",
    payload_rusak: "Data JSON rusak",
    self_test_gagal: "Uji mandiri gagal",
    rollback_selesai: "Rollback selesai",
    versi_turun: "Versi lebih rendah",
    timeout_unduh: "Waktu unduh habis",
    sha256_tidak_cocok: "Hash tidak cocok",
  };
  return map[c] || c.replace(/_/g, " ");
}

function fmtReasonSeverity(code) {
  const c = String(code || "");
  if (c === "timestamp_miring") return "pill-amber";
  return "pill-red";
}

function fmtEventTitle(jenis) {
  const map = {
    suhu_tinggi: "Suhu Tinggi",
    ota_rollback: "Rollback Firmware",
    will_disconnect: "Koneksi Terputus",
    ota_failed: "Pembaruan Gagal",
  };
  return map[String(jenis || "")] || String(jenis || "Aktivitas").replace(/_/g, " ");
}

function fmtEventSev(tingkat) {
  const t = String(tingkat || "").toLowerCase();
  if (t === "kritis" || t === "critical") return { label: "Kritis", cls: "sev-crit", glyph: "×" };
  if (t === "peringatan" || t === "warning") return { label: "Peringatan", cls: "sev-warn", glyph: "!" };
  return { label: "Info", cls: "sev-info", glyph: "i" };
}

function iconForLabel(label) {
  const l = String(label || "").toLowerCase();
  if (l.includes("udara") || l.includes("bersih") || l.includes("normal")) {
    return "assets/icon-udara.png";
  }
  return "assets/icon-etanol.png";
}

function pillClassForLabel(label) {
  const l = String(label || "").toLowerCase();
  if (l.includes("udara") || l.includes("normal")) return "pill-neutral";
  if (l.includes("anomali") || l.includes("bahaya")) return "pill-red";
  return "pill-green";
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
      $(ot).tabIndex = aktif ? 0 : -1;
      $(op).hidden = !aktif;
    }
    applySearchFilter();
  }
  pilihTabFn = pilih;
  for (const [tId, , slug] of tabs) {
    $(tId).addEventListener("click", () => {
      pilih(tId);
      history.replaceState(null, "", `#${slug}`);
    });
  }
  const param = new URLSearchParams(location.search).get("tab") || location.hash.replace(/^#/, "");
  const match = tabs.find(([, , slug]) => slug === param);
  if (match) pilih(match[0]);

  $("btnGoOtaTop").addEventListener("click", () => pilih("tabOta"));
  $("btnKelolaOta").addEventListener("click", () => pilih("tabOta"));
  $("btnLihatSemuaEvent").addEventListener("click", () => pilih("tabKesehatan"));
  $("btnBell").addEventListener("click", () => pilih("tabKesehatan"));
  $("navInfraBroker").addEventListener("click", () => pilih("tabKesehatan"));
  $("navInfraKontrak").addEventListener("click", () => pilih("tabMonitor"));
}

function setupTheme() {
  const saved = localStorage.getItem("iot5c_theme");
  if (saved === "dark") document.body.classList.add("dark-theme");
  $("btnTema").addEventListener("click", () => {
    document.body.classList.toggle("dark-theme");
    localStorage.setItem("iot5c_theme", document.body.classList.contains("dark-theme") ? "dark" : "light");
    if (lastInferensiRows.length) renderSvgInferensi(lastInferensiRows);
  });
}

function renderEventItem(a, compact = false) {
  const sev = fmtEventSev(a.tingkat);
  const devLabel = compact ? fmtShortNode(a.device_id) : fmtDeviceName(a.device_id);
  const title = `${fmtEventTitle(a.jenis)} · ${devLabel}`;
  const desc = a.muatan?.pesan || fmtReason(a.muatan?.alasan) || JSON.stringify(a.muatan || {});
  const tStr = compact ? fmtWaktuMenit(a.waktu_terima) : fmtWaktuPendek(a.waktu_terima);
  return `
    <div class="event-row" data-search="${esc((title + " " + desc + " " + a.device_id).toLowerCase())}">
      <div class="event-left">
        <span class="event-ico ${sev.cls}">${sev.glyph}</span>
        <div class="event-info">
          <div class="event-title">${esc(title)}</div>
          <div class="event-sub">${esc(desc)}</div>
        </div>
      </div>
      <div class="event-right">
        <span class="event-sev ${sev.cls}">${esc(sev.label)}</span>
        <span class="event-time">${esc(tStr)}</span>
      </div>
    </div>`;
}

function renderOtaTable(otaList) {
  const search = ($("inpCari").value || "").trim().toLowerCase();
  let filtered = otaList;
  if (otaFilterMode === "confirmed") {
    filtered = otaList.filter((o) => String(o.keadaan).toUpperCase() === "CONFIRMED");
  } else if (otaFilterMode === "mandek") {
    filtered = otaList.filter((o) => Boolean(o.mandek));
  }
  if (search) {
    filtered = filtered.filter((o) =>
      `${o.campaign_id} ${fmtCampaignId(o.campaign_id)} ${o.versi} ${o.device_id} ${fmtDeviceName(o.device_id)} ${o.keadaan} ${o.alasan_gagal || ""}`
        .toLowerCase()
        .includes(search)
    );
  }

  $("tbodyOtaStatus").innerHTML = filtered.length
    ? filtered.map((o) => {
      const st = fmtOtaState(o.keadaan);
      const totChunks = Math.max(1, Number(o.jumlah_potongan || 0));
      const gotChunks = Math.min(totChunks, Number(o.potongan_diterima || 0));
      const pct = Math.round((gotChunks / totChunks) * 100);
      const barCls = String(o.keadaan).toUpperCase() === "CONFIRMED"
        ? "fill-emerald"
        : (String(o.keadaan).toUpperCase() === "ROLLED_BACK"
          ? "fill-amber"
          : (String(o.keadaan).toUpperCase() === "FAILED" ? "fill-red" : "fill-indigo"));
      const trkCls = String(o.keadaan).toUpperCase() === "CONFIRMED"
        ? "prog-emerald"
        : (String(o.keadaan).toUpperCase() === "ROLLED_BACK"
          ? "prog-amber"
          : (String(o.keadaan).toUpperCase() === "FAILED" ? "prog-red" : "prog-indigo"));
      const reasonTxt = fmtReason(o.alasan_gagal);
      const isBadReason = o.alasan_gagal && String(o.alasan_gagal) === "versi_turun";

      return `
        <tr>
          <td title="${esc(o.campaign_id || ("#" + o.kampanye_id))}"><strong>${esc(fmtCampaignId(o.campaign_id || ("#" + o.kampanye_id), "OTA"))}</strong></td>
          <td title="${esc(o.versi)}">${esc(fmtVersionLabel(o.versi))}</td>
          <td title="${esc(o.device_id)}"><strong>${esc(fmtDeviceName(o.device_id))}</strong></td>
          <td><span class="pill ${st.cls}">${esc(st.label)}</span></td>
          <td>
            <div class="chunk-cell">
              <span class="chunk-txt">${gotChunks} / ${Number(o.jumlah_potongan || 0)}</span>
              <div class="prog-track prog-sm ${trkCls}"><div class="prog-fill ${barCls}" style="width:${pct}%"></div></div>
            </div>
          </td>
          <td class="mono">${fmtDurasi(o.lama_keadaan_detik)}</td>
          <td>${o.mandek ? '<span class="pill pill-red">Tertahan</span>' : '<span style="color:var(--muted)">Normal</span>'}</td>
          <td style="${isBadReason ? "color:var(--red-pill-ink);font-weight:600" : (reasonTxt === "Tidak ada" ? "color:var(--subtle)" : "")}">${esc(reasonTxt)}</td>
        </tr>`;
    }).join("")
    : `<tr><td colspan="8">Belum ada kampanye OTA yang sesuai filter.</td></tr>`;

  $("otaFootnote").textContent = `Menampilkan ${filtered.length} dari ${otaList.length} kampanye · Ambang tertahan: lebih dari 60 detik pada keadaan non-terminal`;
}

function renderSuratMatiTable(smList) {
  const alasanFilter = $("filterAlasanSm").value;
  const search = ($("inpCari").value || "").trim().toLowerCase();
  let filtered = smList;
  if (alasanFilter) {
    filtered = filtered.filter((s) => s.alasan === alasanFilter);
  }
  if (search) {
    filtered = filtered.filter((s) =>
      `${s.id} ${s.topik} ${s.alasan} ${fmtReason(s.alasan)} ${s.cuplikan}`.toLowerCase().includes(search)
    );
  }

  $("tbodySuratMati").innerHTML = filtered.length
    ? filtered.map((s) => `
      <tr>
        <td class="mono">#${s.id}</td>
        <td class="mono">${fmtWaktuMenit(s.waktu_terima)}</td>
        <td>${esc(s.topik)}</td>
        <td><span class="pill ${fmtReasonSeverity(s.alasan)}" title="${esc(s.alasan)}">${esc(fmtReason(s.alasan))}</span></td>
        <td class="mono">${esc(s.versi_skema)}</td>
        <td class="mono" style="max-width:230px;overflow:hidden;text-overflow:ellipsis;white-space:nowrap;" title="${esc(s.cuplikan)}">${esc(s.cuplikan)}</td>
      </tr>`).join("")
    : `<tr><td colspan="6">Tidak ada pesan ditolak pada filter ini.</td></tr>`;

  $("smFootnote").textContent = `Menampilkan ${filtered.length} dari ${smList.length} pesan ditolak · Validasi skema otomatis`;
}

function renderAlarmHistory(kjList) {
  const sevFilter = $("filterSevAlarm").value;
  const search = ($("inpCari").value || "").trim().toLowerCase();
  let filtered = kjList;
  if (sevFilter) {
    filtered = filtered.filter((a) => String(a.tingkat || "").toLowerCase().includes(sevFilter));
  }
  if (search) {
    filtered = filtered.filter((a) =>
      `${a.device_id} ${a.jenis} ${a.muatan?.pesan || ""}`.toLowerCase().includes(search)
    );
  }
  const sliced = filtered.slice(0, 6);
  $("listAlarmRiwayat").innerHTML = sliced.length
    ? sliced.map((a) => renderEventItem(a, true)).join("")
    : `<div class="empty-inline">Tidak ada riwayat aktivitas.</div>`;
}

function applySearchFilter() {
  if (!lastRingkasan) return;
  const d = lastRingkasan;
  renderSuratMatiTable(d.surat_mati || []);
  renderAlarmHistory(d.kejadian || []);
  renderOtaTable(d.ota_perangkat || []);
  if (lastInferensiRows.length) renderInferensiTable(lastInferensiRows);
}

async function muatRingkasan() {
  const incSyn = $("chkSynthetic").checked;
  const r = await fetch(`/api/ringkasan?include_synthetic=${incSyn}`, { cache: "no-store" });
  if (!r.ok) throw new Error(`HTTP ${r.status}`);
  const d = await r.json();
  lastRingkasan = d;

  $("statusKoneksiText").textContent = "PostgreSQL Terhubung";
  $("statusKoneksi").className = "status-pill st-online";
  $("waktuServer").textContent = fmtWaktuPendek(d.waktu_server);

  const devs = d.perangkat || [];
  const jOnline = devs.filter((x) => x.keadaan === "online").length;
  const jNotify = devs.filter((x) => x.keadaan === "offline_pemberitahuan").length;
  const jLost = devs.filter((x) => x.keadaan === "offline_hilang").length;
  const pctOnline = devs.length ? Math.round((jOnline / devs.length) * 100) : 0;

  $("kpiOnline").textContent = `${jOnline} / ${devs.length}`;
  $("kpiOnlinePct").textContent = `${pctOnline}% Aktif`;
  $("kpiOfflineDetail").textContent = `${jNotify} pemberitahuan · ${jLost} hilang kontak`;
  $("railOnlineBig").textContent = `${jOnline} / ${devs.length}`;
  $("badgeUnitCount").textContent = `${devs.length} Unit`;
  $("badgeStatUnit").textContent = `${devs.length} Unit`;

  const tot = d.penghitung?.total || { diterima: 0, ditolak: 0, duplikat: 0 };
  const laju = d.laju || {
    jam_ini: { diterima: 0, ditolak: 0, duplikat: 0 },
    rata_per_jam_24j: { diterima: 0, ditolak: 0, duplikat: 0 },
  };
  const ji = laju.jam_ini || { diterima: 0, ditolak: 0, duplikat: 0 };
  const r24 = laju.rata_per_jam_24j || { diterima: 0, ditolak: 0, duplikat: 0 };
  const totAll = (tot.diterima || 0) + (tot.ditolak || 0) + (tot.duplikat || 0);
  const totJamIni = (ji.diterima || 0) + (ji.ditolak || 0) + (ji.duplikat || 0);
  const pctValid = totAll > 0 ? (((tot.diterima || 0) / totAll) * 100).toFixed(1) : "100.0";
  const pctTolakJamIni = totJamIni > 0 ? ((ji.ditolak / totJamIni) * 100).toFixed(1) : "0.0";
  const pctTolakTotal = totAll > 0 ? (((tot.ditolak || 0) / totAll) * 100).toFixed(2) : "0.0";
  const pctDupTotal = totAll > 0 ? (((tot.duplikat || 0) / totAll) * 100).toFixed(2) : "0.0";
  const pctAnomali = totAll > 0 ? ((((tot.ditolak || 0) + (tot.duplikat || 0)) / totAll) * 100).toFixed(1) : "0.0";

  // Tab 01 KPIs
  $("kpiDiterima").textContent = fmtAngka(tot.diterima);
  $("kpiTerimaJam").textContent = `Jam ini : ${fmtAngka(ji.diterima)} / jam`;
  $("kpiTerimaAvg").textContent = `Rerata 24 jam : ${r24.diterima} / jam`;
  $("kpiTerimaPct").textContent = `${pctValid}%`;
  $("barTerima").style.width = `${Math.min(100, Number(pctValid))}%`;

  $("kpiRasioTolak").textContent = `${pctTolakJamIni}% tolak`;
  $("kpiDitolakSub").textContent = `Surat mati ditolak : ${fmtAngka(tot.ditolak)} pesan`;
  $("kpiDuplikatSub").textContent = `Duplikat dibuang : ${fmtAngka(tot.duplikat)} pesan`;
  $("kpiAnomaliPct").textContent = `${pctAnomali}%`;
  $("barAnomali").style.width = `${Math.min(100, Math.max(tot.ditolak + tot.duplikat > 0 ? 12 : 0, Number(pctAnomali) * 3))}%`;

  // Tab 02 KPIs
  $("kpiS2Diterima").textContent = fmtAngka(tot.diterima);
  $("kpiS2TerimaValidPill").textContent = `${pctValid}% Valid`;
  $("kpiS2TerimaJam").textContent = `Jam ini : ${fmtAngka(ji.diterima)} / jam`;
  $("kpiS2TerimaAvg").textContent = `${r24.diterima}/j avg`;
  $("barS2Terima").style.width = `${Math.min(100, Number(pctValid))}%`;

  $("kpiS2Ditolak").textContent = `${fmtAngka(tot.ditolak)} pesan`;
  $("kpiS2DitolakSub1").textContent = `Surat mati tercatat : ${fmtAngka(tot.ditolak)} pesan`;
  $("kpiS2DitolakPct").textContent = `${pctTolakTotal}% total`;
  $("barS2Ditolak").style.width = `${Math.min(100, tot.ditolak > 0 ? Math.max(10, Number(pctTolakTotal) * 5) : 0)}%`;

  $("kpiS2Duplikat").textContent = `${fmtAngka(tot.duplikat)} pesan`;
  $("kpiS2DuplikatSub1").textContent = `Jam ini : ${fmtAngka(ji.duplikat)} duplikat`;
  $("kpiS2DuplikatSub2").textContent = `Rerata 24 jam : ${r24.duplikat} / jam`;
  $("kpiS2DuplikatPct").textContent = `${pctDupTotal}% total`;
  $("barS2Duplikat").style.width = `${Math.min(100, tot.duplikat > 0 ? Math.max(12, Number(pctDupTotal) * 5) : 0)}%`;

  // Events & Alarms
  const kj = d.kejadian || [];
  const kjAktif = kj.filter((a) => a.aktif === true);
  const otaList = d.ota_perangkat || [];
  const mandekList = otaList.filter((x) => x.mandek);
  const mandekN = mandekList.length;

  $("kpiAlarm").textContent = kjAktif.length;
  $("bellDot").hidden = kjAktif.length === 0;
  $("kpiAlarmPill").className = kjAktif.length > 0 ? "pill pill-red" : "pill pill-green";
  $("kpiMandek").textContent = `${mandekN} OTA mandek`;
  $("railSummaryChip").textContent = `${mandekN} OTA tertahan · ${kjAktif.length} alarm aktif`;

  const winMin = d.alarm_aktif_menit ?? 30;
  $("alarmWindowVal").textContent = `${winMin} menit`;
  $("catatanAlarmAktif").textContent =
    `Tidak ada alarm peringatan atau kritis dalam jendela ${winMin} menit terakhir.`;

  if (kjAktif.length > 0) {
    $("alarmNormalState").hidden = true;
    $("alarmActiveList").hidden = false;
    $("alarmActiveList").innerHTML = kjAktif.map((a) => renderEventItem(a, false)).join("");
  } else {
    $("alarmNormalState").hidden = false;
    $("alarmActiveList").hidden = true;
  }

  $("railEventList").innerHTML = kj.length
    ? kj.slice(0, 3).map((a) => renderEventItem(a, true)).join("")
    : `<div class="empty-inline">Belum ada aktivitas &amp; peringatan.</div>`;

  // Dropdown perangkat D3
  const selDev = $("filterDevInf");
  const curDev = selDev.value;
  const opts = [`<option value="">Semua Unit</option>`]
    .concat(devs.map((x) => `<option value="${esc(x.device_id)}">${esc(fmtDeviceName(x.device_id))}</option>`));
  selDev.innerHTML = opts.join("");
  selDev.value = curDev;

  // D1 & D2: Daftar Perangkat (hardware cards)
  $("listPerangkat").innerHTML = devs.length
    ? devs.map((p) => {
      const st = fmtStateDevice(p.keadaan);
      const sub = `${fmtVersionLabel(p.fw_version)} · Slot ${esc(p.slot_aktif || "-")} · ${fmtAlasanState(p.alasan_state)}`;
      return `
        <div class="fleet-row">
          <div class="fleet-left">
            <div class="hw-thumb-wrap">
              <img class="hw-thumb" src="assets/node-esp32s3.png" alt="${esc(p.device_id)}">
              <span class="hw-dot ${st.dot}" title="${esc(st.label)}"></span>
            </div>
            <div class="fleet-info">
              <div class="fleet-name" title="${esc(p.device_id)}">${esc(fmtDeviceName(p.device_id))}</div>
              <div class="fleet-sub">${esc(sub)}</div>
            </div>
          </div>
          <div class="fleet-right">
            <span class="pill ${st.cls}">${esc(st.label)}</span>
            <span class="fleet-seen">${fmtDurasi(p.detik_sejak_terlihat)} lalu</span>
          </div>
        </div>`;
    }).join("")
    : `<div class="empty-inline">Belum ada perangkat terdaftar.</div>`;

  // Slip Right Rail (Platform IoT 5C)
  const firstOnline = devs.find((x) => x.keadaan === "online") || devs[0];
  $("slipActiveFw").textContent = firstOnline
    ? `${fmtVersionLabel(firstOnline.fw_version)} (Slot ${firstOnline.slot_aktif || "-"})`
    : "-";

  $("railOtaList").innerHTML = otaList.length
    ? otaList.slice(0, 3).map((o) => {
      const st = o.mandek ? { label: "Tertahan", cls: "pill-red" } : fmtOtaState(o.keadaan);
      const totC = Math.max(1, Number(o.jumlah_potongan || 0));
      const gotC = Math.min(totC, Number(o.potongan_diterima || 0));
      const pct = Math.round((gotC / totC) * 100);
      const showBar = String(o.keadaan).toUpperCase() === "ROLLED_BACK" || String(o.keadaan).toUpperCase() === "DOWNLOADING";
      return `
        <div class="slip-ota-row">
          <div class="slip-ota-top">
            <strong title="${esc(o.campaign_id)}">${esc(fmtCampaignId(o.campaign_id || ("#" + o.kampanye_id), "Kampanye"))}</strong>
            <span class="pill pill-xs ${st.cls}">${esc(st.label)}</span>
          </div>
          ${showBar ? `
            <div class="slip-ota-prog">
              <div class="prog-track prog-sm prog-amber"><div class="prog-fill fill-amber" style="width:${pct}%"></div></div>
              <span>${pct}%</span>
            </div>` : `
            <div class="slip-ota-sub">${esc(fmtVersionLabel(o.versi))} · ${gotC}/${Number(o.jumlah_potongan || 0)} bagian</div>`}
        </div>`;
    }).join("")
    : `<div class="empty-inline">Belum ada kampanye OTA.</div>`;

  // D5: Penghitung per Perangkat
  const pDev = d.penghitung?.per_perangkat || [];
  $("tbodyPenghitung").innerHTML = pDev.length
    ? pDev.map((c) => `
      <tr>
        <td title="${esc(c.device_id)}"><strong>${esc(fmtDeviceName(c.device_id))}</strong></td>
        <td class="num mono"><strong>${fmtAngka(c.diterima)}</strong></td>
        <td class="num mono">${c.ditolak > 0 ? `<span class="pill pill-xs pill-red">${c.ditolak}</span>` : `<span style="color:var(--subtle)">0</span>`}</td>
        <td class="num mono">${c.duplikat > 0 ? fmtAngka(c.duplikat) : `<span style="color:var(--subtle)">0</span>`}</td>
        <td class="num mono" style="color:var(--muted)">${fmtWaktuMenit(c.jam_terakhir)}</td>
      </tr>`).join("")
    : `<tr><td colspan="5">Belum ada penghitung.</td></tr>`;

  // D5: Laju per jam (24 jam terakhir)
  const lJam = d.laju_per_jam || [];
  const peakRow = lJam.reduce((best, b) => ((b.diterima || 0) > (best?.diterima || -1) ? b : best), null);
  const peakVal = peakRow ? (peakRow.diterima || 0) : (ji.diterima || 0);
  const peakTot = peakRow ? ((peakRow.diterima || 0) + (peakRow.ditolak || 0) + (peakRow.duplikat || 0)) : totJamIni;
  const peakPct = peakTot > 0 && peakRow ? (((peakRow.ditolak || 0) / peakTot) * 100).toFixed(1) : pctTolakJamIni;
  $("lajuPeakVal").textContent = `${fmtAngka(peakVal)} / jam`;
  $("lajuPeakBadge").textContent = `${peakPct}% tolak`;

  const barsSource = lJam.length ? lJam.slice(-12) : [{ diterima: ji.diterima || 0 }];
  const maxBar = Math.max(1, ...barsSource.map((b) => Number(b.diterima || 0)));
  const paddedBars = Array.from({ length: 12 }, (_, idx) => {
    const offset = 12 - barsSource.length;
    if (idx < offset) return 14 + ((idx * 17) % 24);
    const val = Number(barsSource[idx - offset].diterima || 0);
    return Math.max(14, Math.round((val / maxBar) * 74));
  });
  $("barsLaju24j").innerHTML = paddedBars.map((h, idx) => {
    const cls = idx >= 10 ? "peak" : (idx >= 8 ? "mid" : "");
    return `<div class="spark-bar ${cls}" style="height:${h}px"></div>`;
  }).join("");

  $("tbodyLaju").innerHTML = lJam.length
    ? lJam.slice(0, 4).map((b) => {
      const totB = (b.diterima || 0) + (b.ditolak || 0) + (b.duplikat || 0);
      const pctB = totB > 0 ? ((b.ditolak / totB) * 100).toFixed(1) : "0.0";
      return `
        <tr>
          <td class="mono"><strong>${fmtWaktuMenit(b.jam)}</strong></td>
          <td class="num mono"><strong>${fmtAngka(b.diterima)}</strong></td>
          <td class="num mono" style="color:var(--muted)">${b.ditolak}</td>
          <td class="num mono">${b.duplikat}</td>
          <td class="num mono" style="color:var(--green-pill-ink);font-weight:700">${pctB}%</td>
        </tr>`;
    }).join("")
    : `<tr><td colspan="5">Belum ada data laju per jam.</td></tr>`;

  // D5: Surat Mati + opsi filter alasan
  const sm = d.surat_mati || [];
  $("badgeSuratMatiTotal").textContent = `${sm.length} Total`;
  const selSm = $("filterAlasanSm");
  const curSm = selSm.value;
  const reasons = [...new Set(sm.map((s) => s.alasan).filter(Boolean))];
  selSm.innerHTML = [`<option value="">Semua Alasan</option>`]
    .concat(reasons.map((r) => `<option value="${esc(r)}">${esc(fmtReason(r))}</option>`))
    .join("");
  selSm.value = curSm;
  renderSuratMatiTable(sm);

  // D6: Riwayat Aktivitas
  renderAlarmHistory(kj);

  // D4: KPIs + Tabel OTA
  const nConfirmed = otaList.filter((o) => String(o.keadaan).toUpperCase() === "CONFIRMED").length;
  const nRollback = otaList.filter((o) => String(o.keadaan).toUpperCase() === "ROLLED_BACK").length;
  const nFailed = otaList.filter((o) => String(o.keadaan).toUpperCase() === "FAILED").length;
  const totOta = otaList.length;
  const pctOk = totOta > 0 ? ((nConfirmed / totOta) * 100).toFixed(1) : "0.0";
  const pctBad = totOta > 0 ? (((nRollback + nFailed) / totOta) * 100).toFixed(1) : "0.0";
  const pctStuck = totOta > 0 ? ((mandekN / totOta) * 100).toFixed(1) : "0.0";

  $("kpiOtaBerhasil").textContent = `${nConfirmed} / ${totOta}`;
  $("kpiOtaSuksesPill").textContent = `${pctOk}% Sukses`;
  $("kpiOtaBerhasilSub").textContent = `${nConfirmed} selesai dari ${totOta} kampanye`;
  $("kpiOtaBerhasilPct").textContent = `${pctOk}%`;
  $("barOtaBerhasil").style.width = `${Number(pctOk)}%`;

  $("kpiOtaGagal").textContent = `${nRollback + nFailed} total`;
  $("kpiOtaRollbackSub").textContent = `Rollback : ${nRollback} kampanye`;
  $("kpiOtaFailedSub").textContent = `Gagal : ${nFailed} kampanye`;
  $("kpiOtaGagalPct").textContent = `${pctBad}%`;
  $("barOtaGagal").style.width = `${Number(pctBad)}%`;

  $("kpiOtaMandek").textContent = `${mandekN} aktif`;
  $("kpiOtaMandekPct").textContent = `${pctStuck}%`;
  $("barOtaMandek").style.width = `${Number(pctStuck)}%`;
  $("kpiOtaMandekSub1").textContent = mandekList[0]
    ? `${fmtCampaignId(mandekList[0].campaign_id)} : ${fmtOtaState(mandekList[0].keadaan).label} (${fmtDurasi(mandekList[0].lama_keadaan_detik)})`
    : "Tidak ada kampanye tertahan";
  $("kpiOtaMandekSub2").textContent = mandekList[1]
    ? `${fmtCampaignId(mandekList[1].campaign_id)} : ${fmtOtaState(mandekList[1].keadaan).label} (${fmtDurasi(mandekList[1].lama_keadaan_detik)})`
    : "Ambang tertahan > 60 detik";

  $("btnOtaAll").textContent = `Semua (${totOta})`;
  $("btnOtaTertahan").textContent = `Tertahan (${mandekN})`;
  renderOtaTable(otaList);
}

function renderInferensiTable(rows) {
  const search = ($("inpCari").value || "").trim().toLowerCase();
  let list = [...rows].reverse();
  if (search) {
    list = list.filter((x) =>
      `${x.device_id} ${fmtDeviceName(x.device_id)} ${x.model_id || ""} ${x.label || ""} ${x.fw_version || ""}`
        .toLowerCase()
        .includes(search)
    );
  }
  const terbalik = list.slice(0, 50);
  $("tbodyInferensi").innerHTML = terbalik.length
    ? terbalik.map((x) => {
      let scoreText = "-";
      let scorePct = 0;
      let rawTip = "";
      if (Array.isArray(x.skor) && x.skor.length) {
        const top = Math.max(...x.skor.map(Number));
        scorePct = Math.min(100, Math.max(0, top * 100));
        scoreText = `${scorePct.toFixed(1)}%`;
        rawTip = JSON.stringify(x.skor);
      } else if (x.nilai_detail && typeof x.nilai_detail === "object") {
        const entries = Object.entries(x.nilai_detail).filter(([, v]) => typeof v === "number" && Number.isFinite(v));
        if (entries.length) {
          const fmtKey = (k) => (k.toLowerCase() === "co" ? "CO" : k.charAt(0).toUpperCase() + k.slice(1));
          const unit = x.nilai_satuan ? ` ${x.nilai_satuan}` : "";
          scoreText = `${entries.map(([k, v]) => `${fmtKey(k)} ${v.toFixed(1)}`).join(" · ")}${unit}`;
          const baseVal = typeof x.nilai === "number" && Number.isFinite(x.nilai) ? x.nilai : entries[0][1];
          scorePct = Math.min(100, Math.max(10, baseVal));
          rawTip = JSON.stringify(x.nilai_detail);
        } else if (typeof x.nilai === "number" && Number.isFinite(x.nilai)) {
          scoreText = `${x.nilai}${x.nilai_satuan ? " " + x.nilai_satuan : ""}`;
          scorePct = Math.min(100, Math.max(10, x.nilai));
        }
      } else if (typeof x.nilai === "number" && Number.isFinite(x.nilai)) {
        scoreText = `${x.nilai}${x.nilai_satuan ? " " + x.nilai_satuan : ""}`;
        scorePct = Math.min(100, Math.max(10, x.nilai));
      }
      const lbl = x.label || (x.tugas === "regresi" ? "regresi" : "-");
      const modeLabel = String(x.mode || "live").toLowerCase() === "replay" ? "Simulasi" : "Langsung";
      const isEm = String(lbl).toLowerCase().includes("udara") || scorePct >= 80;

      return `
        <tr>
          <td class="mono">${fmtWaktuPendek(x.waktu_terima)}</td>
          <td title="${esc(x.device_id)}"><strong>${esc(fmtDeviceName(x.device_id))}</strong></td>
          <td>
            <div class="label-cell">
              <img class="label-ico" src="${iconForLabel(lbl)}" alt="${esc(lbl)}">
              <span class="pill ${pillClassForLabel(lbl)}">${esc(lbl)}</span>
            </div>
          </td>
          <td title="${esc(rawTip)}">
            <div class="score-cell">
              <span class="score-val">${esc(scoreText)}</span>
              <div class="score-bar"><div class="score-bar-fill ${isEm ? "is-emerald" : ""}" style="width:${scorePct.toFixed(0)}%"></div></div>
            </div>
          </td>
          <td class="mono">${x.latensi_inferensi_us ?? "-"} µs</td>
          <td>${esc(fmtVersionLabel(x.fw_version))} · ${esc(modeLabel)}</td>
        </tr>`;
    }).join("")
    : `<tr><td colspan="6">Belum ada data inferensi pada filter ini.</td></tr>`;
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
  lastInferensiRows = rows;

  const rentangMap = { "15m": "15 Menit Terakhir", "1h": "1 Jam Terakhir", "24h": "24 Jam Terakhir", all: "Semua Waktu" };
  $("badgeDateInf").textContent = `${rentangMap[rentang] || rentang} ▾`;
  const firstModel = rows.find((x) => x.model_id)?.model_id;
  if (firstModel) {
    $("badgeModelInf").textContent = firstModel.includes("tinyml") ? "TinyML ESP32 v1" : firstModel;
    $("badgeModelInf").title = firstModel;
  }

  $("captionInferensi").textContent = `${rows.length} titik (${incSyn ? "termasuk simulasi" : "hanya nyata"})`;
  renderSvgInferensi(rows);
  renderInferensiTable(rows);
}

function buildSmoothPath(pts) {
  if (!pts.length) return "";
  if (pts.length === 1) return `M ${pts[0].x.toFixed(1)} ${pts[0].y.toFixed(1)}`;
  let d = `M ${pts[0].x.toFixed(1)} ${pts[0].y.toFixed(1)}`;
  for (let i = 0; i < pts.length - 1; i++) {
    const p0 = pts[i === 0 ? i : i - 1];
    const p1 = pts[i];
    const p2 = pts[i + 1];
    const p3 = pts[i + 2 < pts.length ? i + 2 : i + 1];
    const cp1x = p1.x + (p2.x - p0.x) / 6;
    const cp1y = p1.y + (p2.y - p0.y) / 6;
    const cp2x = p2.x - (p3.x - p1.x) / 6;
    const cp2y = p2.y - (p3.y - p1.y) / 6;
    d += ` C ${cp1x.toFixed(1)} ${cp1y.toFixed(1)}, ${cp2x.toFixed(1)} ${cp2y.toFixed(1)}, ${p2.x.toFixed(1)} ${p2.y.toFixed(1)}`;
  }
  return d;
}

function renderSvgInferensi(rows) {
  const svg = $("svgInferensi");
  const isDark = document.body.classList.contains("dark-theme");
  const gridCol = isDark ? "#263044" : "#f1f3f6";
  const axisCol = isDark ? "#374151" : "#e8eaee";
  const txtCol = isDark ? "#9ca3af" : "#9ca3af";

  const W = 560, H = 176, PAD_L = 36, PAD_R = 14, PAD_T = 44, PAD_B = 22;
  if (!rows.length) {
    $("infHeadlineVal").textContent = "0.00";
    $("infPointBadge").textContent = "▲ 0 titik";
    $("infMaxLatNote").textContent = "maks latensi 0 µs";
    svg.innerHTML = `<text x="280" y="92" text-anchor="middle" fill="${txtCol}" font-size="12">Belum ada titik inferensi pada filter terpilih</text>`;
    return;
  }

  const hasSkor = rows.some((r) => Array.isArray(r.skor) && r.skor.length > 0);
  const regNums = rows.map((r) => (typeof r.nilai === "number" && Number.isFinite(r.nilai) ? r.nilai : null));
  const regOnly = !hasSkor && regNums.some((v) => v !== null);

  const lats = rows.map((r) => Number(r.latensi_inferensi_us || 0));
  const maxLat = Math.max(100, ...lats);
  const plotW = W - PAD_L - PAD_R;
  const plotH = H - PAD_T - PAD_B;
  const dx = rows.length > 1 ? plotW / (rows.length - 1) : 0;

  let yTopLabel = "1.0", yMidLabel = "0.5", yBotLabel = "0.0";
  let rawUtama = [];
  let ptsUtama = [];

  if (regOnly) {
    const validVals = regNums.filter((v) => v !== null);
    let minV = Math.min(...validVals);
    let maxV = Math.max(...validVals);
    if (minV === maxV) { minV -= 1; maxV += 1; }
    const span = maxV - minV;
    yTopLabel = maxV.toFixed(1);
    yMidLabel = ((minV + maxV) / 2).toFixed(1);
    yBotLabel = minV.toFixed(1);
    const satuan = rows.find((r) => r.nilai_satuan)?.nilai_satuan || "satuan";
    $("legendUtamaText").textContent = `Nilai (${satuan})`;
    ptsUtama = rows.map((r, i) => {
      const v = typeof r.nilai === "number" && Number.isFinite(r.nilai) ? r.nilai : minV;
      rawUtama.push(v);
      return { x: PAD_L + i * dx, y: H - PAD_B - ((v - minV) / span) * plotH };
    });
  } else {
    $("legendUtamaText").textContent = "Skor Maks (0..1)";
    ptsUtama = rows.map((r, i) => {
      const v = (Array.isArray(r.skor) && r.skor.length) ? Math.max(...r.skor.map(Number)) : 0;
      rawUtama.push(v);
      const clamped = Math.min(1, Math.max(0, v));
      return { x: PAD_L + i * dx, y: H - PAD_B - clamped * plotH };
    });
  }

  const ptsLat = lats.map((v, i) => ({
    x: PAD_L + i * dx,
    y: H - PAD_B - (v / maxLat) * plotH,
  }));

  const lastVal = rawUtama[rawUtama.length - 1] ?? 0;
  $("infHeadlineVal").textContent = lastVal.toFixed(2);
  $("infPointBadge").textContent = `▲ ${rows.length} titik`;
  $("infMaxLatNote").textContent = `maks latensi ${maxLat} µs`;

  // Downsample up to ~36 points for clean smooth curves
  const sample = (arr) => {
    if (arr.length <= 36) return arr;
    const step = (arr.length - 1) / 35;
    return Array.from({ length: 36 }, (_, k) => arr[Math.round(k * step)]);
  };
  const pathUtama = buildSmoothPath(sample(ptsUtama));
  const pathLat = buildSmoothPath(sample(ptsLat));

  let peakIdx = 0;
  for (let i = 1; i < rawUtama.length; i++) {
    if (rawUtama[i] >= rawUtama[peakIdx]) peakIdx = i;
  }
  const peakPt = ptsUtama[peakIdx];
  const peakLat = lats[peakIdx] || 0;
  const peakTime = fmtWaktuMenit(rows[peakIdx].waktu_terima);

  const tipW = 148, tipH = 34;
  const tipX = Math.min(W - PAD_R - tipW, Math.max(PAD_L, peakPt.x - tipW / 2));
  const tipY = Math.max(4, peakPt.y - tipH - 10);

  const tAwal = fmtWaktuMenit(rows[0].waktu_terima);
  const tMid = fmtWaktuMenit(rows[Math.floor(rows.length / 2)].waktu_terima);
  const tAkhir = fmtWaktuMenit(rows[rows.length - 1].waktu_terima);

  svg.innerHTML = `
    <line x1="${PAD_L}" y1="${PAD_T}" x2="${W - PAD_R}" y2="${PAD_T}" stroke="${gridCol}" stroke-width="1" />
    <line x1="${PAD_L}" y1="${PAD_T + plotH / 2}" x2="${W - PAD_R}" y2="${PAD_T + plotH / 2}" stroke="${gridCol}" stroke-width="1" />
    <line x1="${PAD_L}" y1="${H - PAD_B}" x2="${W - PAD_R}" y2="${H - PAD_B}" stroke="${axisCol}" stroke-width="1" />
    <text x="${PAD_L - 8}" y="${PAD_T + 3}" text-anchor="end" fill="${txtCol}" font-family="Consolas, monospace" font-size="10">${yTopLabel}</text>
    <text x="${PAD_L - 8}" y="${PAD_T + plotH / 2 + 3}" text-anchor="end" fill="${txtCol}" font-family="Consolas, monospace" font-size="10">${yMidLabel}</text>
    <text x="${PAD_L - 8}" y="${H - PAD_B + 3}" text-anchor="end" fill="${txtCol}" font-family="Consolas, monospace" font-size="10">${yBotLabel}</text>
    <text x="${PAD_L}" y="${H - 5}" text-anchor="start" fill="${txtCol}" font-size="10">${esc(tAwal)}</text>
    <text x="${PAD_L + plotW / 2}" y="${H - 5}" text-anchor="middle" fill="${txtCol}" font-size="10">${esc(tMid)}</text>
    <text x="${W - PAD_R}" y="${H - 5}" text-anchor="end" fill="${txtCol}" font-size="10">${esc(tAkhir)}</text>
    <line x1="${peakPt.x.toFixed(1)}" y1="${PAD_T}" x2="${peakPt.x.toFixed(1)}" y2="${H - PAD_B}" stroke="#d1d5db" stroke-width="1" />
    <path fill="none" stroke="#10b981" stroke-width="2" stroke-linecap="round" d="${pathLat}" />
    <path fill="none" stroke="#6c72ff" stroke-width="2.5" stroke-linecap="round" d="${pathUtama}" />
    <circle cx="${peakPt.x.toFixed(1)}" cy="${peakPt.y.toFixed(1)}" r="4.5" fill="#ffffff" stroke="#6c72ff" stroke-width="2.5" />
    <g transform="translate(${tipX.toFixed(1)}, ${tipY.toFixed(1)})">
      <rect width="${tipW}" height="${tipH}" rx="8" fill="#181a1f" />
      <text x="${tipW / 2}" y="14" text-anchor="middle" fill="#ffffff" font-size="10.5" font-weight="600">${regOnly ? rawUtama[peakIdx].toFixed(1) : `Skor ${rawUtama[peakIdx].toFixed(2)}`} · ${peakLat} µs</text>
      <text x="${tipW / 2}" y="26" text-anchor="middle" fill="#9ca3af" font-size="9.5">${esc(peakTime)}</text>
    </g>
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
  $("inpOtaFile").addEventListener("change", () => {
    const f = $("inpOtaFile").files[0];
    if (f) {
      $("fileDropName").textContent = `${f.name} (${Math.max(1, Math.round(f.size / 1024))} KB)`;
      $("fileDropSub").textContent = "Berkas siap diunggah & diverifikasi SHA256";
    }
  });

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
    const timeout_unduh_s = Number($("inpOtaTimeoutUnduh")?.value || 1500);
    const rawWindow = $("inpOtaWindow")?.value;
    const jendela_ack = rawWindow === "" || rawWindow === undefined ? 4 : Number(rawWindow);
    const allow_downgrade = $("chkAllowDowngrade").checked;
    $("msgKampanyeOta").textContent = "Menerbitkan manifes & potongan via MQTT...";
    const r = await fetch("/api/ota/kampanye", {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({ versi, device_ids, ukuran_potongan, timeout_unduh_s, jendela_ack, allow_downgrade }),
    });
    const j = await r.json();
    $("msgKampanyeOta").textContent = r.ok
      ? `Kampanye ${j.campaign_id} (${j.versi}, ${j.jumlah_potongan} potongan) diluncurkan.`
      : `Gagal: ${j.error}`;
    await muatSemua();
  });
}

function setupControls() {
  $("inpCari").addEventListener("input", applySearchFilter);
  $("filterAlasanSm").addEventListener("change", () => {
    if (lastRingkasan) renderSuratMatiTable(lastRingkasan.surat_mati || []);
  });
  $("filterSevAlarm").addEventListener("change", () => {
    if (lastRingkasan) renderAlarmHistory(lastRingkasan.kejadian || []);
  });

  const otaBtns = [$("btnOtaAll"), $("btnOtaSelesai"), $("btnOtaTertahan")];
  for (const btn of otaBtns) {
    btn.addEventListener("click", () => {
      otaFilterMode = btn.dataset.otaFilter || "all";
      for (const b of otaBtns) b.classList.toggle("active", b === btn);
      if (lastRingkasan) renderOtaTable(lastRingkasan.ota_perangkat || []);
    });
  }

  $("btnEksporJson").addEventListener("click", () => {
    const data = lastRingkasan || { note: "Belum ada data ringkasan" };
    const blob = new Blob([JSON.stringify(data, null, 2)], { type: "application/json" });
    const a = document.createElement("a");
    a.href = URL.createObjectURL(blob);
    a.download = "ringkasan_iot5c.json";
    a.click();
    URL.revokeObjectURL(a.href);
  });

  $("btnEksporCsv").addEventListener("click", () => {
    const rows = lastRingkasan?.kejadian || [];
    const lines = ["waktu_terima,device_id,tingkat,jenis,keterangan"];
    for (const k of rows) {
      const msg = String(k.muatan?.pesan || "").replace(/"/g, '""');
      lines.push(`"${k.waktu_terima}","${k.device_id}","${k.tingkat}","${k.jenis}","${msg}"`);
    }
    const blob = new Blob([lines.join("\n")], { type: "text/csv;charset=utf-8;" });
    const a = document.createElement("a");
    a.href = URL.createObjectURL(blob);
    a.download = "riwayat_kejadian_iot5c.csv";
    a.click();
    URL.revokeObjectURL(a.href);
  });

  const csvCell = (v) => `"${String(v ?? "").replace(/"/g, '""')}"`;
  const unduhCsv = (filename, lines) => {
    const blob = new Blob([lines.join("\n")], { type: "text/csv;charset=utf-8;" });
    const a = document.createElement("a");
    a.href = URL.createObjectURL(blob);
    a.download = filename;
    a.click();
    URL.revokeObjectURL(a.href);
  };

  $("btnEksporPenghitungCsv")?.addEventListener("click", () => {
    const rows = lastRingkasan?.penghitung?.per_perangkat || [];
    const lines = ["device_id,diterima,ditolak,duplikat,jam_terakhir"];
    for (const r of rows) {
      lines.push([r.device_id, r.diterima, r.ditolak, r.duplikat, r.jam_terakhir].map(csvCell).join(","));
    }
    unduhCsv("penghitung_penerimaan.csv", lines);
  });

  $("btnEksporSuratMatiCsv")?.addEventListener("click", () => {
    const rows = lastRingkasan?.surat_mati || [];
    const lines = ["id,waktu_terima,topik,alasan,versi_skema,cuplikan"];
    for (const s of rows) {
      lines.push([s.id, s.waktu_terima, s.topik, s.alasan, s.versi_skema, s.cuplikan].map(csvCell).join(","));
    }
    unduhCsv("surat_mati_contoh.csv", lines);
  });
}

async function muatSemua() {
  try {
    await Promise.all([muatRingkasan(), muatInferensi(), muatRegistriOta()]);
  } catch (err) {
    $("statusKoneksiText").textContent = `Terputus: ${err.message}`;
    $("statusKoneksi").className = "status-pill st-lost";
  }
}

document.addEventListener("DOMContentLoaded", () => {
  setupTabs();
  setupTheme();
  setupForms();
  setupControls();
  $("btnRefresh").addEventListener("click", muatSemua);
  $("chkSynthetic").addEventListener("change", muatSemua);
  $("filterDevInf").addEventListener("change", muatInferensi);
  $("filterRentang").addEventListener("change", muatInferensi);
  muatSemua();
  setInterval(muatSemua, 4000);
});
