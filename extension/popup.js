// FastDL Studio - Popup Script (v3.1.1)
const SERVER_URL = "http://127.0.0.1:48123";
const $ = (id) => document.getElementById(id);

document.addEventListener("DOMContentLoaded", async () => {
  const el = {
    badge: $("status-badge"), statusText: $("status-text"),
    pageTitle: $("page-title"), pageUrl: $("page-url"),
    quality: $("quality-select"), folder: $("folder-select"), warp: $("warp-check"),
    dlBtn: $("download-btn"), dlLabel: $("download-label"), queueBtn: $("queue-btn"),
    feedback: $("feedback-msg"), openApp: $("open-app-btn"), openFolder: $("open-folder-btn"),
    engTitle: $("engine-title"), engDesc: $("engine-desc"),
    engBtn: $("engine-toggle-btn"), engBtnText: $("engine-btn-text"),
    capture: $("capture-toggle"), live: $("live-card"),
    liveActive: $("live-active"), liveQueued: $("live-queued"),
    liveSpeed: $("live-speed"), liveWarp: $("live-warp"),
    appSub: $("app-sub"), extVer: $("ext-version"),
  };

  let currentTab = { url: "", title: "" };
  let online = false;
  let foldersLoaded = false;
  let busy = false;
  let saved = { quality: "", saveDir: "", useWarp: false };

  // ---------------------------------------------------------------- helpers
  function fmtSpeed(bps) {
    if (!bps || bps <= 0) return "0 KB/s";
    if (bps >= 1048576) return (bps / 1048576).toFixed(1) + " MB/s";
    return Math.round(bps / 1024) + " KB/s";
  }

  function showFeedback(text, type) {
    el.feedback.textContent = text;
    el.feedback.className = "feedback-msg" + (type === "error" ? " feedback-error" : "");
  }

  function launchProtocol(url) {
    let f = $("fvd-launcher-frame");
    if (!f) {
      f = document.createElement("iframe");
      f.id = "fvd-launcher-frame";
      f.style.display = "none";
      document.body.appendChild(f);
    }
    f.src = url;
  }

  async function api(path, opts = {}, timeout = 2500) {
    const ctl = new AbortController();
    const t = setTimeout(() => ctl.abort(), timeout);
    try {
      const resp = await fetch(SERVER_URL + path, { ...opts, signal: ctl.signal });
      return resp;
    } finally {
      clearTimeout(t);
    }
  }

  function isDownloadable(url) {
    return /^https?:\/\//i.test(url || "");
  }

  // ----------------------------------------------------------------- storage
  const store = chrome.storage && chrome.storage.local;
  if (store) {
    saved = await new Promise((res) =>
      store.get({ quality: "", saveDir: "", useWarp: false, captureEnabled: true }, (r) => res(r))
    );
    el.capture.checked = saved.captureEnabled !== false;
    // Kayıtlı kalite artık listede yoksa varsayılan seçenek kalır
    if ([...el.quality.options].some((o) => o.value === saved.quality)) el.quality.value = saved.quality;
    el.warp.checked = !!saved.useWarp;
  }

  el.quality.addEventListener("change", () => store && store.set({ quality: el.quality.value }));
  el.folder.addEventListener("change", () => store && store.set({ saveDir: el.folder.value }));
  el.warp.addEventListener("change", () => store && store.set({ useWarp: el.warp.checked }));
  el.capture.addEventListener("change", () => {
    const enabled = el.capture.checked;
    store && store.set({ captureEnabled: enabled });
    showFeedback(enabled ? "İndirme yakalama açıldı." : "İndirme yakalama kapatıldı.");
  });

  // -------------------------------------------------------------- active tab
  try {
    const tabs = await chrome.tabs.query({ active: true, currentWindow: true });
    if (tabs && tabs[0]) {
      currentTab = { url: tabs[0].url || "", title: tabs[0].title || "" };
      el.pageTitle.textContent = currentTab.title || "İsimsiz Sayfa";
      el.pageUrl.textContent = currentTab.url;
    }
  } catch (_e) {
    el.pageTitle.textContent = "Sekme bilgisi alınamadı";
  }

  // ------------------------------------------------------------------- state
  function applyOnline(state) {
    online = true;
    el.badge.className = "badge badge-online";
    el.statusText.textContent = "Bağlı";
    el.engTitle.textContent = "Motor hazır";
    el.engDesc.textContent = "İndirmeler anında başlatılır";
    el.engBtnText.textContent = "Kapat";
    el.engBtn.classList.add("is-on");
    el.live.classList.remove("hidden");
    el.appSub.textContent = "v" + (state.version || "3.1.1") + " · çalışıyor";
    el.liveActive.textContent = String(state.active_count || 0);
    el.liveQueued.textContent = String(state.queued_count || 0);
    el.liveSpeed.textContent = fmtSpeed(state.total_speed_bps || 0);
    const w = state.warp || {};
    el.liveWarp.textContent = w.connected ? "Açık" : (w.installed === false ? "Yok" : "Kapalı");
  }

  function applyOffline() {
    online = false;
    el.badge.className = "badge badge-sleep";
    el.statusText.textContent = "Uykuda";
    el.engTitle.textContent = "Motor uykuda";
    el.engDesc.textContent = "İndirme anında otomatik uyanır";
    el.engBtnText.textContent = "Başlat";
    el.engBtn.classList.remove("is-on");
    el.live.classList.add("hidden");
    el.appSub.textContent = "İndirme Yöneticisi";
  }

  async function refresh() {
    try {
      const resp = await api("/api/state", {}, 1200);
      if (!resp.ok) throw new Error("offline");
      const state = await resp.json();
      applyOnline(state);
      if (!foldersLoaded) loadFolders();
      return true;
    } catch (_e) {
      applyOffline();
      return false;
    }
  }

  async function loadFolders() {
    foldersLoaded = true;
    try {
      const resp = await api("/api/folders/presets");
      const data = await resp.json();
      const presets = data.presets || [];
      el.folder.innerHTML = "";
      const def = document.createElement("option");
      def.value = "";
      def.textContent = "Uygulama varsayılanı";
      el.folder.appendChild(def);
      presets.forEach((p) => {
        const o = document.createElement("option");
        o.value = p.path;
        o.textContent = p.label;
        o.title = p.path;
        el.folder.appendChild(o);
      });
      if (saved.saveDir && presets.some((p) => p.path === saved.saveDir)) {
        el.folder.value = saved.saveDir;
      }
    } catch (_e) {
      foldersLoaded = false;
    }
  }

  // Beklenmez: uygulama kapalıyken bağlantı denemesi düğmeleri kilitlemesin
  const firstCheck = refresh();
  const poll = setInterval(refresh, 1500);
  window.addEventListener("unload", () => clearInterval(poll));

  try {
    const v = chrome.runtime.getManifest().version;
    el.extVer.textContent = "eklenti v" + v;
  } catch (_e) {}

  // ----------------------------------------------------------- engine toggle
  async function waitOnline(maxMs) {
    const start = Date.now();
    while (Date.now() - start < maxMs) {
      if (await refresh()) return true;
      await new Promise((r) => setTimeout(r, 400));
    }
    return false;
  }

  el.engBtn.addEventListener("click", async () => {
    el.engBtn.disabled = true;
    await firstCheck;
    if (online) {
      try { await api("/api/stop", { method: "POST" }); } catch (_e) { launchProtocol("fastdl://stop"); }
      showFeedback("Motor kapatıldı.");
      applyOffline();
      el.engBtn.disabled = false;
    } else {
      launchProtocol("fastdl://start");
      showFeedback("Motor arka planda başlatılıyor...");
      await waitOnline(5000);
      el.engBtn.disabled = false;
    }
  });

  // --------------------------------------------------------------- downloads
  async function submit(mode) {
    if (busy) return;
    if (!isDownloadable(currentTab.url)) {
      showFeedback("Bu sayfada indirilecek bir bağlantı bulunamadı.", "error");
      return;
    }
    busy = true;
    el.dlBtn.disabled = true;
    el.queueBtn.disabled = true;
    const label = el.dlLabel.textContent;
    el.dlLabel.textContent = "İletiliyor...";
    await firstCheck;

    try {
      chrome.runtime.sendMessage({ action: "START_MONITORING" });
    } catch (_e) {}

    try {
      const body = {
        urls: [currentTab.url],
        url: currentTab.url,
        quality: el.quality.value,
        start_mode: mode,
        page_url: currentTab.url,
        title: currentTab.title || "",
        source: "extension",
      };
      if (el.folder.value) body.save_dir = el.folder.value;
      if (el.warp.checked) body.use_warp = true;

      if (!online) {
        // İstek arka plana devredilir; açılış izni sorulurken popup kapansa da kaybolmaz
        const pending = chrome.runtime.sendMessage({ action: "ADD_ITEM_WHEN_ONLINE", body });
        launchProtocol("fastdl://start");
        showFeedback("Uygulama açılıyor, indirme otomatik eklenecek...");
        const result = await pending;
        if (result && result.success) {
          showFeedback(mode === "now" ? "İndirme başlatıldı." : "Sıraya eklendi.");
          refresh();
        } else {
          showFeedback("Uygulamaya bağlanılamadı. Elle açıp tekrar deneyin.", "error");
        }
        return;
      }

      const resp = await api(
        "/api/items/add",
        { method: "POST", headers: { "Content-Type": "application/json" }, body: JSON.stringify(body) },
        6000
      );
      const data = await resp.json();
      if (!resp.ok || !data.success) throw new Error("İstek kabul edilmedi");

      if (mode === "now") {
        showFeedback(el.warp.checked ? "İndirme WARP tüneliyle başlatıldı." : "İndirme başlatıldı.");
        setTimeout(() => window.close(), 1100);
      } else {
        showFeedback("Sıraya eklendi. Kuyruk başlatılınca indirilecek.");
        refresh();
      }
    } catch (_e) {
      showFeedback("İndirme iletilemedi. Motorun açık olduğundan emin olun.", "error");
    } finally {
      busy = false;
      el.dlBtn.disabled = false;
      el.queueBtn.disabled = false;
      el.dlLabel.textContent = label;
    }
  }

  el.dlBtn.addEventListener("click", () => submit("now"));
  el.queueBtn.addEventListener("click", () => submit("queue_bottom"));

  // ----------------------------------------------------------------- footer
  el.openApp.addEventListener("click", async () => {
    await firstCheck;
    if (online) {
      try { await api("/api/open", { method: "POST" }); } catch (_e) { launchProtocol("fastdl://open"); }
    } else {
      launchProtocol("fastdl://open");
    }
    setTimeout(() => window.close(), 700);
  });

  el.openFolder.addEventListener("click", async () => {
    await firstCheck;
    if (online) {
      try { await api("/api/folder", { method: "POST" }); } catch (_e) { launchProtocol("fastdl://folder"); }
    } else {
      launchProtocol("fastdl://folder");
    }
    setTimeout(() => window.close(), 700);
  });
});
