const SVG = {
  Video: '<svg viewBox="0 0 24 24" class="ico"><rect x="2" y="4" width="20" height="16" rx="2"/><polygon points="10 9 16 12 10 15 10 9"/></svg>',
  "Müzik": '<svg viewBox="0 0 24 24" class="ico"><path d="M9 18V5l12-2v13"/><circle cx="6" cy="18" r="3"/><circle cx="18" cy="16" r="3"/></svg>',
  Program: '<svg viewBox="0 0 24 24" class="ico"><rect x="4" y="4" width="16" height="16" rx="2"/><path d="M9 9h6v6H9z"/></svg>',
  "Arşiv": '<svg viewBox="0 0 24 24" class="ico"><path d="M21 8v13H3V8"/><path d="M1 3h22v5H1z"/><path d="M10 12h4"/></svg>',
  Belge: '<svg viewBox="0 0 24 24" class="ico"><path d="M14 2H6a2 2 0 0 0-2 2v16a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2V8z"/><polyline points="14 2 14 8 20 8"/></svg>',
  "Diğer": '<svg viewBox="0 0 24 24" class="ico"><path d="M3 7v11a2 2 0 0 0 2 2h14a2 2 0 0 0 2-2V9a2 2 0 0 0-2-2h-7l-2-2H5a2 2 0 0 0-2 2z"/></svg>',
  play: '<svg viewBox="0 0 24 24" class="ico"><polygon points="6 4 20 12 6 20 6 4"/></svg>',
  pause: '<svg viewBox="0 0 24 24" class="ico"><rect x="6" y="4" width="4" height="16"/><rect x="14" y="4" width="4" height="16"/></svg>',
  clock: '<svg viewBox="0 0 24 24" class="ico"><circle cx="12" cy="12" r="9"/><polyline points="12 7 12 12 15 15"/></svg>',
  folder: '<svg viewBox="0 0 24 24" class="ico"><path d="M3 7v11a2 2 0 0 0 2 2h14a2 2 0 0 0 2-2V9a2 2 0 0 0-2-2h-7l-2-2H5a2 2 0 0 0-2 2z"/></svg>',
  sliders: '<svg viewBox="0 0 24 24" class="ico"><line x1="4" y1="21" x2="4" y2="14"/><line x1="4" y1="10" x2="4" y2="3"/><line x1="12" y1="21" x2="12" y2="12"/><line x1="12" y1="8" x2="12" y2="3"/><line x1="20" y1="21" x2="20" y2="16"/><line x1="20" y1="12" x2="20" y2="3"/></svg>',
  trash: '<svg viewBox="0 0 24 24" class="ico"><path d="M3 6h18M8 6V4h8v2M19 6l-1 14H6L5 6"/></svg>',
  up: '<svg viewBox="0 0 24 24" class="ico"><polyline points="18 15 12 9 6 15"/></svg>',
  down: '<svg viewBox="0 0 24 24" class="ico"><polyline points="6 9 12 15 18 9"/></svg>',
  top: '<svg viewBox="0 0 24 24" class="ico"><polyline points="17 11 12 6 7 11"/><polyline points="17 18 12 13 7 18"/></svg>',
  shield: '<svg viewBox="0 0 24 24" class="ico"><path d="M12 2l7 4v6c0 5-3.5 9-7 10-3.5-1-7-5-7-10V6l7-4z"/></svg>',
};

const FILTER_META = {
  all: ["Tüm İndirmeler", "Tüm indirilen, duraklatılmış ve sıradaki dosyalar"],
  active: ["Aktif İndirilenler", "Şu anda çok bağlantılı olarak indirilen dosyalar"],
  queued: ["İndirme Sırası (Kuyruk)", "Yukarı / aşağı oklarla indirme sırasını düzenleyin"],
  paused: ["Duraklatılanlar", "Kaldığı bayttan devam ettirilebilir indirmeler"],
  completed: ["Tamamlananlar", "Başarıyla diske kaydedilmiş dosyalar"],
  error: ["Hatalılar", "Tekrar denenebilecek veya düzenlenebilecek öğeler"],
  "cat:Video": ["Videolar", "Video dosyaları ve akış kayıtları"],
  "cat:Müzik": ["Müzikler", "Ses ve müzik dosyaları"],
  "cat:Program": ["Programlar", "Kurulum dosyaları ve uygulamalar"],
  "cat:Arşiv": ["Arşivler", "ZIP, RAR, 7Z ve disk kalıpları"],
  "cat:Belge": ["Belgeler", "PDF, Office ve dokümanlar"],
  "cat:Diğer": ["Diğer Dosyalar", "Diğer tüm uzantılar"],
};

const appState = {
  items: [],
  settings: null,
  presets: [],
  warp: { installed: false, connected: false, status_raw: "", warp_enabled: false, warp_mode: "proxy", proxy_port: 40000 },
  queueRunning: false,
  pendingCaptures: [],
  filter: "all",
  search: "",
  selectedId: null,
  activeCaptureId: null,
  pollTimer: null,
};

function esc(s) {
  return String(s ?? "")
    .replace(/&/g, "&amp;")
    .replace(/</g, "&lt;")
    .replace(/>/g, "&gt;")
    .replace(/"/g, "&quot;");
}

function fmtSize(bytes) {
  if (bytes == null || bytes < 0) return "Bilinmiyor";
  const units = ["B", "KB", "MB", "GB", "TB"];
  let val = Number(bytes);
  for (const u of units) {
    if (val < 1024 || u === "TB") {
      return (u === "B" || u === "KB") ? `${Math.round(val)} ${u}` : `${val.toFixed(2)} ${u}`;
    }
    val /= 1024;
  }
  return `${val.toFixed(2)} TB`;
}

function fmtSpeed(bps) {
  if (!bps || bps <= 0) return "0 KB/s";
  return `${fmtSize(bps)}/s`;
}

function fmtEta(secs) {
  if (!secs || secs <= 0 || !Number.isFinite(secs)) return "";
  const s = Math.floor(secs);
  const h = Math.floor(s / 3600);
  const m = Math.floor((s % 3600) / 60);
  const rem = s % 60;
  if (h > 99) return "∞";
  if (h > 0) return `${h} sa ${String(m).padStart(2, "0")} dk`;
  if (m > 0) return `${m} dk ${String(rem).padStart(2, "0")} sn`;
  return `${rem} sn`;
}

function toast(msg, isErr = false) {
  const root = document.getElementById("toast-root");
  const el = document.createElement("div");
  el.className = `toast ${isErr ? "err" : ""}`;
  el.textContent = msg;
  root.appendChild(el);
  setTimeout(() => el.remove(), 3600);
}

async function apiJson(url, opts = {}) {
  const resp = await fetch(url, {
    headers: { "Content-Type": "application/json" },
    ...opts,
  });
  return resp.json();
}

function openModal(id) {
  document.getElementById(id).classList.remove("hidden");
}
function closeModal(id) {
  document.getElementById(id).classList.add("hidden");
}

// ------------------------------------------------------------------ Telemetry & Render
async function refreshState() {
  try {
    const data = await apiJson("/api/state");
    appState.items = data.items || [];
    appState.settings = data.settings || appState.settings;
    appState.queueRunning = Boolean(data.queue_running);
    appState.pendingCaptures = data.pending_captures || [];
    if (data.warp) appState.warp = data.warp;

    applyTheme(appState.settings?.theme || "dark");
    renderTopbar(data);
    renderSidebar();
    renderList();
    renderInspector();
    checkCaptureModal();

    const nextMs = (data.active_count > 0 || appState.queueRunning) ? 400 : 1200;
    clearTimeout(appState.pollTimer);
    appState.pollTimer = setTimeout(refreshState, nextMs);
  } catch (_e) {
    clearTimeout(appState.pollTimer);
    appState.pollTimer = setTimeout(refreshState, 1500);
  }
}

function applyTheme(theme) {
  if (theme === "light") {
    document.body.classList.add("theme-light");
    document.body.classList.remove("theme-dark");
  } else {
    document.body.classList.add("theme-dark");
    document.body.classList.remove("theme-light");
  }
}

function renderTopbar(data) {
  document.getElementById("version-text").textContent = `v${data.version || "3.1.1"}`;
  const maxConc = appState.settings?.max_concurrent || 3;
  document.getElementById("tel-speed").textContent = fmtSpeed(data.total_speed_bps || 0);
  document.getElementById("tel-active").textContent = `${data.active_count || 0}/${maxConc} Aktif`;

  const qBtn = document.getElementById("btn-queue-toggle");
  const qIcon = document.getElementById("queue-toggle-icon");
  const qTxt = document.getElementById("queue-toggle-text");
  const qBadge = document.getElementById("queue-badge-hdr");
  const qCount = data.queued_count || 0;

  if (appState.queueRunning) {
    qBtn.className = "btn btn-queue-on";
    qIcon.innerHTML = SVG.pause;
    qTxt.textContent = "Sırayı Durdur";
  } else {
    qBtn.className = "btn btn-queue-off";
    qIcon.innerHTML = SVG.play;
    qTxt.textContent = "Sırayı Başlat";
  }

  if (qCount > 0) {
    qBadge.textContent = String(qCount);
    qBadge.classList.remove("hidden");
  } else {
    qBadge.classList.add("hidden");
  }

  const banner = document.getElementById("queue-banner");
  if (qCount > 0 && !appState.queueRunning) {
    document.getElementById("queue-banner-cnt").textContent = String(qCount);
    banner.classList.remove("hidden");
  } else {
    banner.classList.add("hidden");
  }

  // WARP Pill update
  const wPill = document.getElementById("btn-warp-pill");
  const wTxt = document.getElementById("warp-pill-text");
  const w = appState.warp || {};
  const isWarpOn = Boolean(w.connected || appState.settings?.warp_enabled);
  wPill.classList.toggle("active", isWarpOn);
  if (!w.installed) {
    wTxt.textContent = "WARP Yok";
  } else if (w.connected) {
    const modeLbl = (w.daemon_mode || "").toLowerCase().includes("proxy") ? "SOCKS5h" : "DoH";
    wTxt.textContent = `WARP Gizli (${modeLbl})`;
  } else if (appState.settings?.warp_enabled) {
    wTxt.textContent = "WARP Hazır";
  } else {
    wTxt.textContent = "WARP Kapalı";
  }

  if (!document.getElementById("modal-warp").classList.contains("hidden")) {
    syncWarpModalUi();
  }
}

function renderSidebar() {
  const items = appState.items;
  const counts = {
    all: items.length,
    active: items.filter((i) => i.status === "downloading" || i.status === "pending").length,
    queued: items.filter((i) => i.status === "queued").length,
    paused: items.filter((i) => i.status === "paused").length,
    completed: items.filter((i) => i.status === "completed").length,
    error: items.filter((i) => i.status === "error").length,
  };
  for (const [k, v] of Object.entries(counts)) {
    const el = document.getElementById(`cnt-${k}`);
    if (el) el.textContent = String(v);
  }
  for (const cat of ["Video", "Müzik", "Program", "Arşiv", "Belge", "Diğer"]) {
    const el = document.getElementById(`cnt-cat-${cat}`);
    if (el) el.textContent = String(items.filter((i) => i.category === cat).length);
  }

  if (appState.settings) {
    const defDir = appState.settings.download_dir || "";
    const dirEl = document.getElementById("sidebar-default-dir");
    dirEl.textContent = defDir;
    dirEl.title = defDir;

    const schedEl = document.getElementById("sidebar-sched-status");
    if (appState.settings.schedule_enabled) {
      schedEl.textContent = appState.settings.schedule_start || "Aktif";
    } else {
      schedEl.textContent = "Kapalı";
    }
  }
}

function getFilteredItems() {
  const f = appState.filter;
  const q = appState.search.trim().toLowerCase();
  let list = appState.items.filter((it) => {
    if (f === "active" && it.status !== "downloading" && it.status !== "pending") return false;
    if (f === "queued" && it.status !== "queued") return false;
    if (f === "paused" && it.status !== "paused") return false;
    if (f === "completed" && it.status !== "completed") return false;
    if (f === "error" && it.status !== "error") return false;
    if (f.startsWith("cat:") && it.category !== f.slice(4)) return false;
    if (q) {
      const hay = `${it.filename} ${it.title} ${it.url} ${it.save_dir}`.toLowerCase();
      if (!hay.includes(q)) return false;
    }
    return true;
  });

  if (f === "queued") {
    list = [...list].sort((a, b) => (a.queue_order || 9999) - (b.queue_order || 9999));
  }
  return list;
}

function itemProgress(it) {
  if (it.status === "completed") return 100;
  if (it.total_size > 0) return Math.min(100, Math.max(0, (it.downloaded / it.total_size) * 100));
  return 0;
}

function statusChipText(it) {
  if (it.status === "downloading") {
    if (it.status_detail) return it.status_detail;
    return it.total_size > 0 ? `%${itemProgress(it).toFixed(1)}` : "İndiriliyor";
  }
  if (it.status === "pending") return "Başlatılıyor";
  if (it.status === "queued") return `Sırada #${it.queue_order || "-"}`;
  if (it.status === "paused") {
    return it.downloaded > 0 && it.total_size > 0
      ? `Duraklatıldı (%${itemProgress(it).toFixed(1)})`
      : "Duraklatıldı";
  }
  if (it.status === "completed") return "Tamamlandı";
  if (it.status === "error") return "Hata";
  return it.status;
}

function renderList() {
  const container = document.getElementById("downloads-list");
  const filtered = getFilteredItems();

  const [t, sub] = FILTER_META[appState.filter] || ["İndirmeler", ""];
  document.getElementById("view-title").textContent = t;
  document.getElementById("view-subtitle").textContent = sub;

  if (!filtered.length) {
    container.innerHTML = `
      <div class="empty-state">
        <div>${SVG.folder}</div>
        <div><strong>Bu görünümde indirme yok</strong></div>
        <div>Yeni link eklemek, toplu indirme sırası oluşturmak veya WARP ile gizli indirmek için <strong>Link / Sıra Ekle</strong> butonuna tıklayın.</div>
      </div>`;
    return;
  }

  container.innerHTML = filtered.map((it) => {
    const pct = itemProgress(it);
    const ico = SVG[it.category] || SVG["Diğer"];
    const name = it.filename || it.title || it.url;
    const isSel = appState.selectedId === it.id;
    const isQueued = it.status === "queued";
    const isDl = it.status === "downloading" || it.status === "pending";
    const isDone = it.status === "completed";

    let sizeTxt = "—";
    if (isDone && it.total_size > 0) sizeTxt = fmtSize(it.total_size);
    else if (it.total_size > 0 && it.downloaded > 0) sizeTxt = `${fmtSize(it.downloaded)} / ${fmtSize(it.total_size)}`;
    else if (it.total_size > 0) sizeTxt = fmtSize(it.total_size);
    else if (it.downloaded > 0) sizeTxt = fmtSize(it.downloaded);

    const spdEta = isDl
      ? `${fmtSpeed(it.speed_bps)}${it.eta_secs > 0 ? " • " + fmtEta(it.eta_secs) : ""}`
      : (it.kind === "media" ? it.quality : `${it.connections} Parça`);

    const rankBadge = isQueued ? `<span class="queue-rank">#${it.queue_order || "-"}</span>` : "";

    const queueReorderBtns = isQueued ? `
      <button class="btn btn-xs btn-ghost" data-act="move_top" data-id="${it.id}" title="Sıranın En Başına Al">${SVG.top}</button>
      <button class="btn btn-xs btn-ghost" data-act="move_up" data-id="${it.id}" title="Yukarı Taşı">${SVG.up}</button>
      <button class="btn btn-xs btn-ghost" data-act="move_down" data-id="${it.id}" title="Aşağı Taşı">${SVG.down}</button>
    ` : "";

    let actionBtns = "";
    if (isDl) {
      actionBtns = `<button class="btn btn-xs btn-ghost" data-act="pause" data-id="${it.id}" title="Duraklat">${SVG.pause}</button>`;
    } else if (isDone) {
      actionBtns = `
        <button class="btn btn-xs btn-primary" data-act="open" data-id="${it.id}" title="Dosyayı Aç">Aç</button>
        <button class="btn btn-xs btn-ghost" data-act="reveal" data-id="${it.id}" title="Klasörde Göster">${SVG.folder}</button>`;
    } else {
      actionBtns = `
        <button class="btn btn-xs btn-primary" data-act="resume" data-id="${it.id}" title="Hemen Başlat / Devam Et">${SVG.play}</button>
        ${isQueued
          ? `<button class="btn btn-xs btn-ghost" data-act="dequeue" data-id="${it.id}" title="Sıradan Çıkar">${SVG.pause}</button>`
          : `<button class="btn btn-xs btn-secondary" data-act="enqueue" data-id="${it.id}" title="Sıraya Koy">${SVG.clock}</button>`}
        <button class="btn btn-xs btn-ghost" data-act="edit" data-id="${it.id}" title="Kayıt Yeri ve Seçenekler">${SVG.sliders}</button>`;
    }

    const limChip = it.speed_limit_kbps > 0 ? `<span class="chip">${it.speed_limit_kbps} KB/s</span>` : "";
    const warpChip = it.use_warp ? `<span class="chip">${SVG.shield} WARP</span>` : "";
    const optChip = it.kind === "media"
      ? `<span class="chip">${esc(it.quality)}</span>`
      : `<span class="chip">${it.active_connections || it.connections}/${it.connections} Parça</span>`;

    return `
      <div class="dl-row ${isSel ? "selected" : ""}" data-row-id="${it.id}">
        <div class="dl-top">
          <div class="dl-left">
            ${rankBadge}
            <span class="dl-cat-ico">${ico}</span>
            <div class="dl-title-col">
              <div class="dl-name" title="${esc(name)}">${esc(name)}</div>
              <div class="dl-chips">
                <span class="chip status-${it.status}">${esc(statusChipText(it))}</span>
                <span class="chip folder-chip" data-act="${isDone ? "reveal" : "edit"}" data-id="${it.id}" title="${esc(it.save_dir)}">${SVG.folder} ${esc(it.save_dir)}</span>
                ${optChip}
                ${warpChip}
                ${limChip}
              </div>
            </div>
          </div>
          <div class="dl-right">
            <div class="dl-metrics">
              <strong>${esc(sizeTxt)}</strong>
              <span class="sub">${esc(spdEta)}</span>
            </div>
            <div class="dl-btns">
              ${queueReorderBtns}
              ${actionBtns}
              <button class="btn btn-xs btn-danger" data-act="delete" data-id="${it.id}" title="Sil (Shift+Tık diskten siler)">${SVG.trash}</button>
            </div>
          </div>
        </div>
        <div class="prog-track">
          <div class="prog-fill ${it.status}" style="width: ${pct.toFixed(1)}%"></div>
        </div>
      </div>`;
  }).join("");
}

function renderInspector() {
  const it = appState.items.find((x) => x.id === appState.selectedId);
  const segBar = document.getElementById("insp-seg-bar");
  const actionsEl = document.getElementById("insp-actions");
  const chgDirBtn = document.getElementById("btn-insp-change-dir");
  const editOptsBtn = document.getElementById("btn-insp-edit-opts");

  if (!it) {
    document.getElementById("insp-ico").innerHTML = SVG.Belge;
    document.getElementById("insp-title").textContent = "Detayları ve canlı parça haritasını görmek için bir indirme seçin";
    document.getElementById("insp-url").textContent = "";
    document.getElementById("insp-seg-meta").textContent = "—";
    document.getElementById("insp-err").textContent = "";
    document.getElementById("insp-save-dir").textContent = "—";
    document.getElementById("insp-options").textContent = "—";
    segBar.innerHTML = "";
    actionsEl.innerHTML = "";
    chgDirBtn.classList.add("hidden");
    editOptsBtn.classList.add("hidden");
    return;
  }

  document.getElementById("insp-ico").innerHTML = SVG[it.category] || SVG["Diğer"];
  document.getElementById("insp-title").textContent = it.filename || it.title || it.url;
  document.getElementById("insp-url").textContent = it.url;
  document.getElementById("insp-save-dir").textContent = it.save_dir;
  document.getElementById("insp-options").textContent =
    `${it.kind === "media" ? it.quality : "Doğrudan HTTP"} • ${it.connections} Parça` +
    (it.use_warp ? " • WARP Gizli" : "") +
    (it.speed_limit_kbps > 0 ? ` • ${it.speed_limit_kbps} KB/s` : "");

  document.getElementById("insp-err").textContent = it.error ? `Hata: ${it.error}` : "";

  const canEdit = it.status !== "downloading" && it.status !== "completed";
  chgDirBtn.classList.toggle("hidden", !canEdit);
  editOptsBtn.classList.toggle("hidden", !canEdit);

  const pct = itemProgress(it);
  document.getElementById("insp-seg-meta").textContent =
    `%${pct.toFixed(1)} • ${it.resumable || it.kind === "media" ? "Devam Edilebilir" : "Tek Akış"} • ${it.segments?.length || 1} Parça`;

  if (it.status === "completed") {
    segBar.innerHTML = `<div class="seg-cell" style="flex:1"><div class="seg-cell-fill" style="width:100%"></div></div>`;
  } else if (it.segments && it.segments.length && it.total_size > 0) {
    segBar.innerHTML = it.segments.map((s) => {
      const cap = Math.max(1, (s.end - s.start) + 1);
      const fill = Math.min(100, (s.downloaded / cap) * 100);
      return `<div class="seg-cell" style="flex:${cap}"><div class="seg-cell-fill" style="width:${fill.toFixed(1)}%"></div></div>`;
    }).join("");
  } else {
    segBar.innerHTML = `<div class="seg-cell" style="flex:1"><div class="seg-cell-fill" style="width:${pct.toFixed(1)}%"></div></div>`;
  }

  actionsEl.innerHTML = `
    <button class="btn btn-xs btn-ghost" onclick="copySelectedUrl()">Linki Kopyala</button>
    <button class="btn btn-xs btn-ghost" onclick="revealSelected()">Klasörü Aç</button>
    ${it.status === "completed" ? `<button class="btn btn-xs btn-danger" onclick="deleteSelectedWithDisk()">Diskten Sil</button>` : ""}
  `;
}

window.copySelectedUrl = () => {
  const it = appState.items.find((x) => x.id === appState.selectedId);
  if (it && navigator.clipboard) {
    navigator.clipboard.writeText(it.url);
    toast("Bağlantı panoya kopyalandı.");
  }
};

window.revealSelected = async () => {
  if (!appState.selectedId) return;
  await apiJson(`/api/items/${appState.selectedId}/reveal`, { method: "POST" });
};

window.deleteSelectedWithDisk = async () => {
  if (!appState.selectedId) return;
  await apiJson(`/api/items/${appState.selectedId}?delete_file=true`, { method: "DELETE" });
  appState.selectedId = null;
  toast("Kayıt ve dosya silindi.");
  refreshState();
};

// ------------------------------------------------------------------ Row Events
document.getElementById("downloads-list").addEventListener("click", async (e) => {
  const actBtn = e.target.closest("[data-act]");
  if (actBtn) {
    e.stopPropagation();
    const id = actBtn.dataset.id;
    const act = actBtn.dataset.act;
    appState.selectedId = id;

    if (act === "open") {
      await apiJson(`/api/items/${id}/open`, { method: "POST" });
      return;
    }
    if (act === "reveal") {
      await apiJson(`/api/items/${id}/reveal`, { method: "POST" });
      return;
    }
    if (act === "edit") {
      openEditModal(id);
      return;
    }
    if (act === "delete") {
      await apiJson(`/api/items/${id}?delete_file=${e.shiftKey ? "true" : "false"}`, { method: "DELETE" });
      if (appState.selectedId === id) appState.selectedId = null;
      refreshState();
      return;
    }
    await apiJson(`/api/items/${id}/action`, {
      method: "POST",
      body: JSON.stringify({ action: act }),
    });
    refreshState();
    return;
  }

  const row = e.target.closest("[data-row-id]");
  if (row) {
    appState.selectedId = row.dataset.rowId;
    renderList();
    renderInspector();
  }
});

// ------------------------------------------------------------------ Folder Presets Helper
async function loadFolderPresetsInto(containerId, inputId) {
  try {
    const res = await apiJson("/api/folders/presets");
    appState.presets = res.presets || [];
    const input = document.getElementById(inputId);
    const wrap = document.getElementById(containerId);
    const curVal = (input.value || "").toLowerCase();

    wrap.innerHTML = appState.presets.map((p) => {
      const isAct = curVal === p.path.toLowerCase();
      return `<button type="button" class="folder-preset-chip ${isAct ? "active" : ""}" data-path="${esc(p.path)}" title="${esc(p.path)}">${esc(p.label)}</button>`;
    }).join("");

    wrap.querySelectorAll(".folder-preset-chip").forEach((chip) => {
      chip.addEventListener("click", () => {
        input.value = chip.dataset.path;
        wrap.querySelectorAll(".folder-preset-chip").forEach((c) => c.classList.remove("active"));
        chip.classList.add("active");
      });
    });
  } catch (_e) {}
}

async function browseNativeFolder(targetInputId, chipsContainerId = null) {
  const input = document.getElementById(targetInputId);
  const res = await apiJson("/api/dialog/pick-folder", {
    method: "POST",
    body: JSON.stringify({ initial: input.value.trim() || null }),
  });
  if (!res.cancelled && res.path) {
    input.value = res.path;
    if (chipsContainerId) loadFolderPresetsInto(chipsContainerId, targetInputId);
  }
}

// ------------------------------------------------------------------ WARP Privacy Modal
function syncWarpModalUi() {
  const w = appState.warp || {};
  const s = appState.settings || {};
  const toggleBtn = document.getElementById("btn-warp-toggle-main");
  const statusDesc = document.getElementById("warp-status-desc");

  if (!w.installed) {
    statusDesc.textContent = "Cloudflare WARP kurulu bulunamadı.";
    toggleBtn.disabled = true;
    toggleBtn.textContent = "Kurulu Değil";
  } else if (w.connected) {
    let modeInfo = "Tam Sistem (WARP + DoH) • DNS & IP Gizli";
    if (w.effective_proxy) {
      modeInfo = `SOCKS5h (${w.effective_proxy}) • DNS & IP Gizli`;
    } else if ((w.daemon_mode || "").toLowerCase() === "dnsoverhttps") {
      modeInfo = "Şifreli DNS (DoH 1.1.1.1) • DNS Gizli";
    }
    statusDesc.textContent = `Bağlı — ${modeInfo}`;
    toggleBtn.disabled = false;
    toggleBtn.textContent = "WARP'ı Kapat";
  } else {
    statusDesc.textContent = `Bağlı Değil (${w.status_raw || "Disconnected"})`;
    toggleBtn.disabled = false;
    toggleBtn.textContent = "WARP'ı Başlat";
  }

  const modeVal = s.warp_mode || "warp_doh";
  document.querySelectorAll('input[name="warp-mode-radio"]').forEach((r) => {
    r.checked = r.value === modeVal;
  });
  document.getElementById("warp-port-input").value = String(s.warp_proxy_port || 40000);
}

async function openWarpModal() {
  openModal("modal-warp");
  document.getElementById("warp-verify-result").classList.add("hidden");
  appState.warp = await apiJson("/api/warp/status");
  syncWarpModalUi();
}

document.getElementById("btn-warp-pill").addEventListener("click", openWarpModal);

document.getElementById("btn-warp-toggle-main").addEventListener("click", async () => {
  const btn = document.getElementById("btn-warp-toggle-main");
  const enable = !Boolean(appState.warp?.connected);
  const modeRadio = document.querySelector('input[name="warp-mode-radio"]:checked');
  const mode = modeRadio ? modeRadio.value : "warp_doh";
  const port = Number(document.getElementById("warp-port-input").value || 40000);

  btn.disabled = true;
  btn.textContent = enable ? "Bağlanıyor..." : "Kapatılıyor...";
  try {
    const res = await apiJson("/api/warp/toggle", {
      method: "POST",
      body: JSON.stringify({ enable, mode, proxy_port: port }),
    });
    if (res.success && (enable ? res.warp?.connected : true)) {
      appState.warp = res.warp;
      const modeMsg = (res.warp?.daemon_mode || "").toLowerCase() === "dnsoverhttps"
        ? "Cloudflare 1.1.1.1 şifreli DNS (DoH) etkin."
        : "Cloudflare WARP gizli tüneli bağlandı.";
      toast(enable ? modeMsg : "Cloudflare WARP kapatıldı.");
      await refreshState();
    } else {
      toast(res.error || "WARP durumu değiştirilemedi.", true);
      await refreshState();
    }
  } finally {
    syncWarpModalUi();
  }
});

document.getElementById("btn-warp-verify").addEventListener("click", async () => {
  const btn = document.getElementById("btn-warp-verify");
  const box = document.getElementById("warp-verify-result");
  btn.disabled = true;
  btn.textContent = "Test ediliyor...";
  box.classList.remove("hidden", "err");
  box.textContent = "Cloudflare Trace üzerinden doğrulama yapılıyor...";
  try {
    const res = await apiJson("/api/warp/verify", { method: "POST" });
    if (!res.ok) {
      box.classList.add("err");
      box.textContent = `Test hatası: ${res.error || "Bağlantı kurulamadı"}`;
    } else {
      box.innerHTML = `
        <strong>${res.warp_active ? "WARP Tüneli Doğrulandı" : "WARP Aktif Değil (Doğrudan Bağlantı)"}</strong><br/>
        <span style="color:var(--text-dim)">
          WARP: <strong>${esc(res.warp_tier)}</strong>
          • Çıkış IP: <strong>${esc(res.masked_ip)}</strong>
          • Konum: <strong>${esc(res.colo || "-")}</strong>
          • Şifreli DNS: <strong>${res.dns_hidden ? "Gizli" : "Standart"}</strong>
        </span>`;
    }
  } finally {
    btn.disabled = false;
    btn.textContent = "Gizlilik Testi Yap";
  }
});

// ------------------------------------------------------------------ Add / Queue Modal
async function openAddModal() {
  const s = appState.settings || {};
  document.getElementById("add-urls").value = "";
  document.getElementById("add-filename").value = "";
  document.getElementById("add-referrer").value = "";
  document.getElementById("add-cookies").value = "";
  document.getElementById("add-category").value = "";
  document.getElementById("add-kind").value = "auto";
  document.getElementById("add-quality").value = s.default_quality || "En İyi Kalite (Oto MP4)";
  document.getElementById("add-conns").value = String(s.default_connections || 8);
  document.getElementById("add-speed-limit").value = "0";
  document.getElementById("add-save-dir").value = s.download_dir || "";
  document.getElementById("add-use-subfolder").checked = Boolean(s.category_subfolders);
  document.getElementById("add-use-warp").checked = Boolean(s.warp_enabled || appState.warp?.connected);

  const probeBox = document.getElementById("add-probe-card");
  probeBox.classList.add("hidden");
  probeBox.classList.remove("err");

  updateAddLinkCount();
  openModal("modal-add");
  await loadFolderPresetsInto("add-folder-chips", "add-save-dir");

  try {
    if (navigator.clipboard && navigator.clipboard.readText) {
      const clip = (await navigator.clipboard.readText()).trim();
      const lines = clip.split(/\r?\n/).map((l) => l.trim()).filter((l) => /^https?:\/\//i.test(l));
      if (lines.length > 0) {
        document.getElementById("add-urls").value = lines.join("\n");
        updateAddLinkCount();
      }
    }
  } catch (_e) {}
}

function parseAddUrls() {
  return document
    .getElementById("add-urls")
    .value.split(/\r?\n/)
    .map((l) => l.trim())
    .filter((l) => /^https?:\/\//i.test(l));
}

function updateAddLinkCount() {
  const urls = parseAddUrls();
  document.getElementById("add-link-count").textContent = `${urls.length} geçerli link`;
  const fnInput = document.getElementById("add-filename");
  fnInput.disabled = urls.length > 1;
  fnInput.placeholder = urls.length > 1
    ? "Toplu modda her link kendi adıyla kaydedilir"
    : "Boş bırakılırsa otomatik isimlendirilir";
}

document.getElementById("add-urls").addEventListener("input", updateAddLinkCount);

document.getElementById("btn-add-paste").addEventListener("click", async () => {
  try {
    const txt = (await navigator.clipboard.readText()).trim();
    if (!txt) return;
    const box = document.getElementById("add-urls");
    box.value = box.value.trim() ? `${box.value.trim()}\n${txt}` : txt;
    updateAddLinkCount();
  } catch (_e) {
    toast("Panoya erişilemedi, Ctrl+V ile yapıştırabilirsiniz.", true);
  }
});

document.getElementById("btn-add-browse").addEventListener("click", () => {
  browseNativeFolder("add-save-dir", "add-folder-chips");
});

document.getElementById("btn-add-probe").addEventListener("click", async () => {
  const urls = parseAddUrls();
  if (!urls.length) {
    toast("Analiz etmek için geçerli bir http/https linki girin.", true);
    return;
  }
  const btn = document.getElementById("btn-add-probe");
  const card = document.getElementById("add-probe-card");
  btn.disabled = true;
  btn.textContent = "Analiz ediliyor...";
  card.classList.remove("hidden", "err");
  card.innerHTML = "Sunucudan dosya / akış bilgileri alınıyor...";

  try {
    const res = await apiJson("/api/probe", {
      method: "POST",
      body: JSON.stringify({
        url: urls[0],
        referrer: document.getElementById("add-referrer").value.trim(),
        cookies: document.getElementById("add-cookies").value.trim(),
      }),
    });
    if (!res.ok) {
      card.classList.add("err");
      card.textContent = `Analiz sonucu: ${res.error || "Bilgi alınamadı"}`;
    } else {
      if (res.filename && urls.length === 1) {
        document.getElementById("add-filename").value = res.filename;
      }
      document.getElementById("add-kind").value = res.kind;
      if (res.formats && res.formats.length) {
        const qSel = document.getElementById("add-quality");
        qSel.innerHTML = res.formats.map((f) => `<option value="${esc(f)}">${esc(f)}</option>`).join("");
      }
      card.innerHTML = `
        <strong>Algılandı:</strong> ${esc(res.title || res.filename || urls[0])}<br/>
        <span style="color:var(--text-dim)">
          Motor: <strong>${res.kind === "media" ? "Video/Akış (yt-dlp)" : "Çok Parçalı HTTP"}</strong>
          • Boyut: <strong>${fmtSize(res.total_size)}</strong>
          • Devam Desteği: <strong>${res.resumable ? "Evet" : "Tekil"}</strong>
          ${res.duration_secs ? `• Süre: <strong>${Math.floor(res.duration_secs / 60)} dk ${res.duration_secs % 60} sn</strong>` : ""}
        </span>`;
    }
  } catch (err) {
    card.classList.add("err");
    card.textContent = `İstek hatası: ${err.message}`;
  } finally {
    btn.disabled = false;
    btn.textContent = "İlk Linki Analiz Et";
  }
});

async function submitAddDownloads(startMode) {
  const urls = parseAddUrls();
  if (!urls.length) {
    toast("Lütfen en az bir geçerli http/https linki girin.", true);
    return;
  }
  const payload = {
    urls,
    filename: urls.length === 1 ? document.getElementById("add-filename").value.trim() : "",
    save_dir: document.getElementById("add-save-dir").value.trim(),
    use_category_subfolder: document.getElementById("add-use-subfolder").checked,
    category: document.getElementById("add-category").value,
    kind: document.getElementById("add-kind").value,
    quality: document.getElementById("add-quality").value,
    connections: Number(document.getElementById("add-conns").value || 8),
    speed_limit_kbps: Number(document.getElementById("add-speed-limit").value || 0),
    referrer: document.getElementById("add-referrer").value.trim(),
    cookies: document.getElementById("add-cookies").value.trim(),
    use_warp: document.getElementById("add-use-warp").checked,
    start_mode: startMode,
    source: "manual",
  };
  const res = await apiJson("/api/items/add", {
    method: "POST",
    body: JSON.stringify(payload),
  });
  closeModal("modal-add");
  if (res.success) {
    toast(startMode === "now" ? `${res.count} indirme başlatıldı.` : `${res.count} link sıraya eklendi.`);
    if (res.items && res.items[0]) appState.selectedId = res.items[0].id;
    refreshState();
  } else {
    toast("İndirme eklenemedi.", true);
  }
}

document.getElementById("btn-submit-now").addEventListener("click", () => submitAddDownloads("now"));
document.getElementById("btn-submit-queue-bottom").addEventListener("click", () => submitAddDownloads("queue_bottom"));
document.getElementById("btn-submit-queue-top").addEventListener("click", () => submitAddDownloads("queue_top"));

// ------------------------------------------------------------------ Edit Item Modal
async function openEditModal(id) {
  const it = appState.items.find((x) => x.id === id);
  if (!it) return;
  document.getElementById("edit-item-id").value = it.id;
  document.getElementById("edit-item-subtitle").textContent = it.url;
  document.getElementById("edit-filename").value = it.filename || it.title || "";
  document.getElementById("edit-save-dir").value = it.save_dir || "";
  document.getElementById("edit-quality").value = it.quality || "En İyi Kalite (Oto MP4)";
  document.getElementById("edit-conns").value = String(it.connections || 8);
  document.getElementById("edit-speed-limit").value = String(it.speed_limit_kbps || 0);
  openModal("modal-edit-item");
  await loadFolderPresetsInto("edit-folder-chips", "edit-save-dir");
}

document.getElementById("btn-edit-browse").addEventListener("click", () => {
  browseNativeFolder("edit-save-dir", "edit-folder-chips");
});

document.getElementById("btn-insp-change-dir").addEventListener("click", async () => {
  if (!appState.selectedId) return;
  const it = appState.items.find((x) => x.id === appState.selectedId);
  if (!it) return;
  const res = await apiJson("/api/dialog/pick-folder", {
    method: "POST",
    body: JSON.stringify({ initial: it.save_dir }),
  });
  if (!res.cancelled && res.path) {
    const actRes = await apiJson(`/api/items/${it.id}/action`, {
      method: "POST",
      body: JSON.stringify({ action: "update_options", save_dir: res.path }),
    });
    if (actRes.success) {
      toast("Kayıt klasörü güncellendi.");
      refreshState();
    } else {
      toast(actRes.error || "Güncellenemedi", true);
    }
  }
});

document.getElementById("btn-insp-edit-opts").addEventListener("click", () => {
  if (appState.selectedId) openEditModal(appState.selectedId);
});

document.getElementById("btn-edit-save").addEventListener("click", async () => {
  const id = document.getElementById("edit-item-id").value;
  const res = await apiJson(`/api/items/${id}/action`, {
    method: "POST",
    body: JSON.stringify({
      action: "update_options",
      filename: document.getElementById("edit-filename").value.trim(),
      save_dir: document.getElementById("edit-save-dir").value.trim(),
      quality: document.getElementById("edit-quality").value,
      connections: Number(document.getElementById("edit-conns").value || 8),
      speed_limit_kbps: Number(document.getElementById("edit-speed-limit").value || 0),
    }),
  });
  if (res.success) {
    closeModal("modal-edit-item");
    toast("İndirme seçenekleri güncellendi.");
    refreshState();
  } else {
    toast(res.error || "Kaydedilemedi.", true);
  }
});

// ------------------------------------------------------------------ Chrome Capture Modal
function checkCaptureModal() {
  if (!appState.pendingCaptures.length) {
    appState.activeCaptureId = null;
    closeModal("modal-capture");
    return;
  }
  const first = appState.pendingCaptures[0];
  if (appState.activeCaptureId === first.id && !document.getElementById("modal-capture").classList.contains("hidden")) {
    return;
  }
  appState.activeCaptureId = first.id;
  document.getElementById("cap-id").value = first.id;
  document.getElementById("cap-filename").value = first.filename || first.title || "";
  document.getElementById("cap-url").value = first.url;
  document.getElementById("cap-save-dir").value = first.suggested_save_dir || appState.settings?.download_dir || "";
  document.getElementById("cap-conns").value = String(appState.settings?.default_connections || 8);
  document.getElementById("cap-quality").value = first.quality || "En İyi Kalite (Oto MP4)";
  document.getElementById("cap-source-info").textContent =
    `Kategori: ${first.category} • Boyut: ${fmtSize(first.file_size)}`;
  openModal("modal-capture");
  loadFolderPresetsInto("cap-folder-chips", "cap-save-dir");
}

document.getElementById("btn-cap-browse").addEventListener("click", () => {
  browseNativeFolder("cap-save-dir", "cap-folder-chips");
});

async function resolveCurrentCapture(accept, startMode = "now") {
  const id = document.getElementById("cap-id").value;
  const first = appState.pendingCaptures.find((c) => c.id === id);
  let body = { accept: false };
  if (accept && first) {
    body = {
      accept: true,
      request: {
        urls: [first.url],
        url: first.url,
        filename: document.getElementById("cap-filename").value.trim(),
        save_dir: document.getElementById("cap-save-dir").value.trim(),
        connections: Number(document.getElementById("cap-conns").value || 8),
        quality: document.getElementById("cap-quality").value,
        referrer: first.referrer,
        page_url: first.page_url,
        cookies: first.cookies,
        user_agent: first.user_agent,
        title: first.title,
        stream_url: first.stream_url,
        file_size: first.file_size,
        source: first.source,
        mime: first.mime,
        start_mode: startMode,
      },
    };
  }
  await apiJson(`/api/captures/${id}/resolve`, {
    method: "POST",
    body: JSON.stringify(body),
  });
  appState.activeCaptureId = null;
  closeModal("modal-capture");
  refreshState();
}

document.getElementById("btn-cap-start").addEventListener("click", () => resolveCurrentCapture(true, "now"));
document.getElementById("btn-cap-queue").addEventListener("click", () => resolveCurrentCapture(true, "queue_bottom"));
document.getElementById("btn-cap-cancel").addEventListener("click", () => resolveCurrentCapture(false));
document.getElementById("btn-cap-dismiss").addEventListener("click", () => resolveCurrentCapture(false));

// ------------------------------------------------------------------ Settings Modal
async function openSettingsModal() {
  const s = await apiJson("/api/settings");
  appState.settings = s;
  document.getElementById("set-download-dir").value = s.download_dir || "";
  document.getElementById("set-category-subfolders").checked = Boolean(s.category_subfolders);
  document.getElementById("set-show-capture-dialog").checked = Boolean(s.show_capture_dialog);
  document.getElementById("set-max-concurrent").value = s.max_concurrent || 3;
  document.getElementById("set-default-conns").value = s.default_connections || 8;
  document.getElementById("set-default-quality").value = s.default_quality || "En İyi Kalite (Oto MP4)";
  document.getElementById("set-global-speed").value = s.global_speed_limit_kbps || 0;
  document.getElementById("set-schedule-enabled").checked = Boolean(s.schedule_enabled);
  document.getElementById("set-schedule-start").value = s.schedule_start || "02:00";
  document.getElementById("set-schedule-stop").value = s.schedule_stop || "";
  document.getElementById("set-theme").value = s.theme || "dark";
  document.getElementById("set-proxy").value = s.proxy || "";
  document.getElementById("set-cookie-browser").value = s.cookie_browser || "Kapalı";
  document.getElementById("set-autostart").checked = Boolean(s.autostart);
  document.getElementById("set-use-aria2").checked = Boolean(s.use_aria2);
  openModal("modal-settings");
}

document.getElementById("btn-set-browse").addEventListener("click", () => {
  browseNativeFolder("set-download-dir");
});

document.getElementById("btn-settings-save").addEventListener("click", async () => {
  const prev = appState.settings || {};
  const next = {
    ...prev,
    download_dir: document.getElementById("set-download-dir").value.trim(),
    category_subfolders: document.getElementById("set-category-subfolders").checked,
    show_capture_dialog: document.getElementById("set-show-capture-dialog").checked,
    max_concurrent: Number(document.getElementById("set-max-concurrent").value || 3),
    default_connections: Number(document.getElementById("set-default-conns").value || 8),
    default_quality: document.getElementById("set-default-quality").value,
    global_speed_limit_kbps: Number(document.getElementById("set-global-speed").value || 0),
    schedule_enabled: document.getElementById("set-schedule-enabled").checked,
    schedule_start: document.getElementById("set-schedule-start").value.trim(),
    schedule_stop: document.getElementById("set-schedule-stop").value.trim(),
    theme: document.getElementById("set-theme").value,
    proxy: document.getElementById("set-proxy").value.trim(),
    cookie_browser: document.getElementById("set-cookie-browser").value,
    autostart: document.getElementById("set-autostart").checked,
    use_aria2: document.getElementById("set-use-aria2").checked,
  };
  await apiJson("/api/settings", { method: "POST", body: JSON.stringify(next) });
  closeModal("modal-settings");
  toast("Ayarlar kaydedildi.");
  refreshState();
});

// ------------------------------------------------------------------ Version & Diagnostics Modal
async function openVersionModal() {
  openModal("modal-version");
  const info = await apiJson("/api/version");
  document.getElementById("ver-subtitle").textContent =
    `Sürüm v${info.app_version} (${info.release_date}) • ${info.engine_mode}`;

  const badge = (ok, okTxt, failTxt) =>
    ok ? `<strong style="color:var(--text)">● ${okTxt}</strong>` : `<span style="color:var(--text-muted)">○ ${failTxt}</span>`;

  document.getElementById("ver-engines").innerHTML = `
    <div class="section-title">İndirme Motorları ve Bileşenler</div>
    <div class="diag-row"><span>HTTP Segmentli Motor:</span><strong style="color:var(--text)">● Yerel Rust (Tokio + Reqwest)</strong></div>
    <div class="diag-row"><span>Cloudflare WARP Tüneli:</span>${badge(appState.warp?.installed, "Kurulu", "Yok")}</div>
    <div class="diag-row"><span>yt-dlp Video Motoru:</span>${badge(info.ytdlp_available, "Hazır", "Bulunamadı")}</div>
    <div class="diag-row"><span>FFmpeg Birleştirici:</span>${badge(info.ffmpeg_available, "Hazır", "Bulunamadı")}</div>
    <div class="diag-row"><span>Aria2c Hızlandırıcı:</span>${badge(info.aria2_available, "Hazır", "Pasif")}</div>
    <div class="diag-row"><span>Node.js JS Çözücü:</span>${badge(info.node_available, "Hazır", "Yok")}</div>
  `;

  document.getElementById("ver-changelog").innerHTML = (info.changelog || []).map((c) => `
    <div class="cl-item">
      <div class="cl-head">v${esc(c.version)} — ${esc(c.title)} <span style="color:var(--text-muted);font-weight:400">(${esc(c.date)})</span></div>
      <ul>${(c.highlights || []).map((h) => `<li>${esc(h)}</li>`).join("")}</ul>
    </div>
  `).join("");
}

document.getElementById("btn-update-ytdlp").addEventListener("click", async () => {
  const btn = document.getElementById("btn-update-ytdlp");
  btn.disabled = true;
  btn.textContent = "Güncelleniyor...";
  try {
    const res = await apiJson("/api/engine/update-ytdlp", { method: "POST" });
    toast(res.message || "Tamamlandı", !res.success);
  } finally {
    btn.disabled = false;
    btn.textContent = "yt-dlp Güncelle";
  }
});

// ------------------------------------------------------------------ Global Bar & Sidebar Wiring
document.querySelectorAll(".nav-item").forEach((btn) => {
  btn.addEventListener("click", () => {
    document.querySelectorAll(".nav-item").forEach((b) => b.classList.remove("active"));
    btn.classList.add("active");
    appState.filter = btn.dataset.filter;
    renderList();
  });
});

document.getElementById("search-input").addEventListener("input", (e) => {
  appState.search = e.target.value;
  renderList();
});

document.getElementById("btn-add-single").addEventListener("click", openAddModal);
document.getElementById("btn-settings").addEventListener("click", openSettingsModal);
document.getElementById("btn-version-pill").addEventListener("click", openVersionModal);

document.getElementById("btn-open-folder").addEventListener("click", () => {
  apiJson("/api/folder", { method: "POST" });
});

document.getElementById("btn-sidebar-change-dir").addEventListener("click", async () => {
  const s = appState.settings || await apiJson("/api/settings");
  const res = await apiJson("/api/dialog/pick-folder", {
    method: "POST",
    body: JSON.stringify({ initial: s.download_dir }),
  });
  if (!res.cancelled && res.path) {
    await apiJson("/api/settings", {
      method: "POST",
      body: JSON.stringify({ ...s, download_dir: res.path }),
    });
    toast(`Varsayılan kayıt yeri güncellendi: ${res.path}`);
    refreshState();
  }
});

async function toggleQueue() {
  const act = appState.queueRunning ? "stop" : "start";
  await apiJson("/api/queue/action", {
    method: "POST",
    body: JSON.stringify({ action: act }),
  });
  toast(act === "start" ? "İndirme sırası başlatıldı." : "İndirme sırası durduruldu.");
  refreshState();
}

document.getElementById("btn-queue-toggle").addEventListener("click", toggleQueue);
document.getElementById("btn-banner-start-q").addEventListener("click", toggleQueue);

document.getElementById("btn-resume-all").addEventListener("click", async () => {
  await apiJson("/api/queue/action", { method: "POST", body: JSON.stringify({ action: "resume_all" }) });
  refreshState();
});
document.getElementById("btn-pause-all").addEventListener("click", async () => {
  await apiJson("/api/queue/action", { method: "POST", body: JSON.stringify({ action: "pause_all" }) });
  refreshState();
});
document.getElementById("btn-clear-done").addEventListener("click", async () => {
  await apiJson("/api/queue/action", { method: "POST", body: JSON.stringify({ action: "clear_completed" }) });
  refreshState();
});

document.querySelectorAll("[data-close]").forEach((btn) => {
  btn.addEventListener("click", () => closeModal(btn.dataset.close));
});

refreshState();
