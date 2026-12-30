// FastDL Studio - Background Service Worker (IDM Mode)
const SERVER_URL = "http://127.0.0.1:48123";

const NORMAL_ICON = {
  "16": "icons/icon16.png",
  "48": "icons/icon48.png",
  "128": "icons/icon128.png"
};

const DOWNLOADING_ICON = {
  "16": "icons/icon_dl16.png",
  "48": "icons/icon_dl48.png",
  "128": "icons/icon_dl128.png"
};

const DEFAULT_CAPTURE_EXTENSIONS = [
  "zip", "rar", "7z", "gz", "tar", "bz2", "xz", "iso", "exe", "msi", "apk", "dmg",
  "mp4", "mkv", "avi", "mov", "webm", "flv", "wmv", "m4v",
  "mp3", "m4a", "flac", "wav", "aac", "ogg",
  "pdf", "doc", "docx", "xls", "xlsx", "ppt", "pptx", "epub",
  "torrent", "bin", "img"
];

const MIME_TO_EXT = {
  "application/zip": "zip",
  "application/x-zip-compressed": "zip",
  "application/vnd.rar": "rar",
  "application/x-rar-compressed": "rar",
  "application/x-7z-compressed": "7z",
  "application/gzip": "gz",
  "application/x-gzip": "gz",
  "application/x-tar": "tar",
  "application/x-bzip2": "bz2",
  "application/x-xz": "xz",
  "application/x-iso9660-image": "iso",
  "application/x-msdownload": "exe",
  "application/x-dosexec": "exe",
  "application/x-msi": "msi",
  "application/vnd.android.package-archive": "apk",
  "application/x-apple-diskimage": "dmg",
  "video/mp4": "mp4",
  "video/x-matroska": "mkv",
  "video/x-msvideo": "avi",
  "video/quicktime": "mov",
  "video/webm": "webm",
  "video/x-flv": "flv",
  "video/x-ms-wmv": "wmv",
  "video/x-m4v": "m4v",
  "audio/mpeg": "mp3",
  "audio/mp3": "mp3",
  "audio/mp4": "m4a",
  "audio/x-m4a": "m4a",
  "audio/flac": "flac",
  "audio/wav": "wav",
  "audio/x-wav": "wav",
  "audio/aac": "aac",
  "audio/ogg": "ogg",
  "application/pdf": "pdf",
  "application/msword": "doc",
  "application/vnd.openxmlformats-officedocument.wordprocessingml.document": "docx",
  "application/vnd.ms-excel": "xls",
  "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet": "xlsx",
  "application/vnd.ms-powerpoint": "ppt",
  "application/vnd.openxmlformats-officedocument.presentationml.presentation": "pptx",
  "application/epub+zip": "epub",
  "application/x-bittorrent": "torrent",
  "application/octet-stream": ""
};

let isMonitoring = false;
let monitorTimer = null;
let isDownloading = false;
let idleCount = 0;
let lastActiveTitle = "";
let lastActiveAt = 0;

// Track downloads initiated by this extension itself and downloads cancelled by IDM capture
const ownDownloadIds = new Set();
const ownDownloadUrls = new Set();
const capturedDownloadIds = new Set();

// Per-tab media sniffer storage: tabId -> Map<origin+pathname, candidate>
const tabMediaMap = new Map();
const MAX_CANDIDATES_PER_TAB = 40;
const MIN_PROGRESSIVE_BYTES = 300 * 1024; // 300 KB
const SEGMENT_PATH_RE = /\.(ts|m4s)$|\/(seg|segment|frag|fragment|chunk)[-_]?\d/i;
const IDLE_POLL_LIMIT = 40; // 40 x 750ms = 30 sn

// Servis çalışanı boşta kapanınca bellek silinir; durum oturum deposundan geri yüklenir
const stateReady = (async () => {
  try {
    const saved = await chrome.storage.session.get({ tabMedia: {}, ownIds: [] });
    for (const [tabId, entries] of Object.entries(saved.tabMedia)) {
      const id = Number(tabId);
      const live = tabMediaMap.get(id);
      tabMediaMap.set(id, new Map([...entries, ...(live || [])]));
    }
    saved.ownIds.forEach((id) => ownDownloadIds.add(id));
  } catch (e) {}
})();

let persistTimer = null;
function persistState() {
  if (persistTimer) return;
  persistTimer = setTimeout(async () => {
    persistTimer = null;
    await stateReady;
    const tabMedia = {};
    for (const [tabId, map] of tabMediaMap) tabMedia[tabId] = Array.from(map);
    chrome.storage.session.set({ tabMedia, ownIds: Array.from(ownDownloadIds) }).catch(() => {});
  }, 300);
}

async function getTabCandidates(tabId) {
  await stateReady;
  const map = tabMediaMap.get(tabId);
  if (!map) return [];
  // Uygulama listedeki son HLS/DASH adresini seçer; tüm kaliteleri içeren ana liste sonda olmalı
  const isMaster = (c) => /master/i.test(c.url) && (c.type === "hls" || c.type === "dash");
  const all = Array.from(map.values());
  return [...all.filter((c) => !isMaster(c)), ...all.filter(isMaster)];
}

// Helper: Extract basename from a file path
function getBasename(filepath) {
  if (!filepath || typeof filepath !== "string") return "";
  return filepath.split(/[\\/]/).pop().trim();
}

// Helper: Extract filename from a URL path
function extractFilenameFromUrl(rawUrl) {
  try {
    const u = new URL(rawUrl);
    const seg = decodeURIComponent(u.pathname.split("/").pop() || "").trim();
    return seg.replace(/[\\/:*?"<>|]/g, "_");
  } catch (e) {
    return "";
  }
}

// Helper: Extract lowercase extension without dot
function getExtensionFromName(name) {
  const base = getBasename(name);
  const idx = base.lastIndexOf(".");
  if (idx <= 0 || idx === base.length - 1) return "";
  return base.slice(idx + 1).toLowerCase().trim();
}

// Helper: Resolve extension from item.filename -> URL path -> item.mime
function resolveDownloadExtension(item) {
  if (item.filename) {
    const ext = getExtensionFromName(item.filename);
    if (ext) return ext;
  }
  const targetUrl = item.finalUrl || item.url || "";
  if (targetUrl) {
    try {
      const u = new URL(targetUrl);
      const ext = getExtensionFromName(u.pathname);
      if (ext) return ext;
    } catch (e) {}
  }
  if (item.mime) {
    const cleanMime = item.mime.toLowerCase().split(";")[0].trim();
    if (MIME_TO_EXT[cleanMime]) return MIME_TO_EXT[cleanMime];
  }
  return "";
}

// Helper: Format cookies for target URL as "a=b; c=d"
async function getCookiesString(targetUrl) {
  if (!targetUrl || !/^https?:\/\//i.test(targetUrl)) return "";
  try {
    const cookies = await chrome.cookies.getAll({ url: targetUrl });
    if (!cookies || cookies.length === 0) return "";
    return cookies.map((c) => `${c.name}=${c.value}`).join("; ");
  } catch (e) {
    return "";
  }
}

// Helper: Ping desktop server status with timeout
async function isDesktopOnline(timeoutMs = 800) {
  try {
    const ctrl = new AbortController();
    const timer = setTimeout(() => ctrl.abort(), timeoutMs);
    const resp = await fetch(`${SERVER_URL}/api/status`, { signal: ctrl.signal });
    clearTimeout(timer);
    return resp.ok;
  } catch (e) {
    return false;
  }
}

async function waitForDesktop(maxMs) {
  const deadline = Date.now() + maxMs;
  while (Date.now() < deadline) {
    if (await isDesktopOnline()) return true;
    await new Promise((r) => setTimeout(r, 500));
  }
  return false;
}

// İstek ancak uygulama yanıt veriyorsa gönderilir; böylece "kapalı" ile "reddetti" karışmaz
async function postToDesktop(path, body, waitMs = 0) {
  const online = (await isDesktopOnline()) || (waitMs > 0 && (await waitForDesktop(waitMs)));
  if (!online) return { success: false, offline: true };
  try {
    const resp = await fetch(`${SERVER_URL}${path}`, {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify(body),
      signal: AbortSignal.timeout(10000)
    });
    const data = await resp.json().catch(() => null);
    if (resp.ok && data && data.success) {
      startMonitoring();
      return { success: true, id: data.id };
    }
    return {
      success: false,
      offline: false,
      error: (data && data.error) || `Uygulama isteği kabul etmedi (${resp.status}).`
    };
  } catch (e) {
    return { success: false, offline: false, error: "Uygulama yanıt vermedi." };
  }
}

// 1. Start Monitoring Download Progress
function startMonitoring() {
  idleCount = 0;
  if (isMonitoring) return;
  isMonitoring = true;

  // Hemen ilk kontrolü yap
  pollStatus();

  // 750ms aralıklarla durumu sorgula
  if (monitorTimer) clearInterval(monitorTimer);
  monitorTimer = setInterval(pollStatus, 750);
}

function stopMonitoring() {
  if (monitorTimer) {
    clearInterval(monitorTimer);
    monitorTimer = null;
  }
  isMonitoring = false;
  idleCount = 0;
}

// 2. Poll Status from Local Desktop Engine
async function pollStatus() {
  try {
    const controller = new AbortController();
    const timeoutId = setTimeout(() => controller.abort(), 1200);
    const resp = await fetch(`${SERVER_URL}/api/status`, { signal: controller.signal });
    clearTimeout(timeoutId);

    if (!resp.ok) throw new Error("Sunucu yanıt vermedi");
    const data = await resp.json();

    if (data.downloading) {
      isDownloading = true;
      idleCount = 0;
      lastActiveTitle = (data.progress && data.progress.title) || "";
      lastActiveAt = Date.now();

      // İkonu "indiriliyor" rozetli ikonla değiştir
      chrome.action.setIcon({ path: DOWNLOADING_ICON });

      const p = data.progress || {};
      const percent = Math.round(p.percent || 0);
      const badgeText = percent > 0 ? `${percent}%` : "DL";

      chrome.action.setBadgeText({ text: badgeText });
      chrome.action.setBadgeBackgroundColor({ color: "#3f3f46" });
      chrome.action.setTitle({
        title: `FastDL Studio: %${percent} indiriliyor... ${p.speed ? "(" + p.speed + ")" : ""}`
      });

    } else {
      // İndirme bittiyse (downloading: false)
      if (isDownloading) {
        // Tamamlandı mı, hata mı verdi, yoksa duraklatıldı mı?
        isDownloading = false;
        showBadgeResult(await getLastOutcome());
        stopMonitoring();
      } else {
        idleCount++;
        // Yakalama penceresi onay bekliyor olabilir; 30 sn indirme başlamazsa durdur
        if (idleCount >= IDLE_POLL_LIMIT) {
          stopMonitoring();
        }
      }
    }

  } catch (err) {
    // Masaüstü kapandıysa veya erişilemiyorsa
    if (isDownloading) {
      isDownloading = false;
      showBadgeResult("idle");
    }
    stopMonitoring();
  }
}

// 3. Son indirmenin sonucu ve rozet
async function getLastOutcome() {
  try {
    const resp = await fetch(`${SERVER_URL}/api/state`, { signal: AbortSignal.timeout(2000) });
    const { items = [] } = await resp.json();
    const since = Math.floor(lastActiveAt / 1000) - 3;
    if (items.some((i) => i.status === "completed" && i.finished_at >= since)) return "done";
    const failed = (i) =>
      i.status === "error" && [i.filename, i.title, i.url].includes(lastActiveTitle);
    if (items.some(failed)) return "error";
  } catch (e) {}
  return "idle";
}

function showBadgeResult(outcome) {
  chrome.action.setIcon({ path: NORMAL_ICON });
  if (outcome === "idle") {
    chrome.action.setBadgeText({ text: "" });
    chrome.action.setTitle({ title: "FastDL Studio" });
    return;
  }
  const failed = outcome === "error";
  chrome.action.setBadgeText({ text: failed ? "!" : "✓" });
  chrome.action.setBadgeBackgroundColor({ color: failed ? "#ef4444" : "#3f3f46" });
  chrome.action.setTitle({
    title: failed ? "FastDL Studio: İndirme başarısız oldu" : "FastDL Studio: İndirme tamamlandı"
  });

  setTimeout(() => {
    if (isDownloading) return;
    chrome.action.setBadgeText({ text: "" });
    chrome.action.setTitle({ title: "FastDL Studio" });
  }, 4000);
}

// 4. Context Menu & Initial Storage Setup
chrome.runtime.onInstalled.addListener(() => {
  // Initialize default storage settings if not already set
  chrome.storage.local.get(["captureEnabled", "captureExtensions"], (res) => {
    const updates = {};
    if (typeof res.captureEnabled !== "boolean") {
      updates.captureEnabled = true;
    }
    if (!Array.isArray(res.captureExtensions) || res.captureExtensions.length === 0) {
      updates.captureExtensions = DEFAULT_CAPTURE_EXTENSIONS;
    }
    if (Object.keys(updates).length > 0) {
      chrome.storage.local.set(updates);
    }
  });

  chrome.contextMenus.removeAll(() => {
    chrome.contextMenus.create({
      id: "fvd-download-context",
      title: "Bu sayfadaki videoyu FastDL Studio ile indir",
      contexts: ["page", "video", "audio"],
      documentUrlPatterns: ["http://*/*", "https://*/*"]
    });

    chrome.contextMenus.create({
      id: "fvd-idm-link-context",
      title: "Bağlantıyı FastDL Studio ile indir",
      contexts: ["link"],
      targetUrlPatterns: ["http://*/*", "https://*/*"]
    });
  });
});

// Bu sitelerde sayfa adresi yeterli; yakalanan parçalı akışlar gönderilmez
const PAGE_URL_HOSTS = /(^|\.)(youtube\.com|youtu\.be|twitter\.com|x\.com|pornhub(premium)?\.com)$/i;

chrome.contextMenus.onClicked.addListener(async (info, tab) => {
  let body;
  if (info.menuItemId === "fvd-idm-link-context") {
    const pageUrl = info.pageUrl || (tab && tab.url) || "";
    body = {
      url: info.linkUrl,
      page_url: pageUrl,
      referrer: pageUrl,
      filename: "",
      cookies: await getCookiesString(info.linkUrl),
      user_agent: navigator.userAgent,
      title: "",
      source: "context_menu"
    };
  } else if (info.menuItemId === "fvd-download-context") {
    // Gömülü oynatıcıda sağ tıklandıysa videonun bulunduğu çerçevenin adresi kullanılır
    const pageUrl = info.frameUrl || info.pageUrl || (tab && tab.url) || "";
    if (!/^https?:/i.test(pageUrl)) return;
    if (PAGE_URL_HOSTS.test(new URL(pageUrl).hostname)) {
      body = { url: pageUrl, source: "extension" };
    } else {
      body = {
        url: pageUrl,
        page_url: pageUrl,
        referrer: info.pageUrl || pageUrl,
        cookies: await getCookiesString(pageUrl),
        user_agent: navigator.userAgent,
        title: (tab && tab.title) || "",
        source: "video_panel",
        video_src: /^https?:/i.test(info.srcUrl || "") ? info.srcUrl : "",
        media_candidates: tab ? await getTabCandidates(tab.id) : []
      };
      // Sağ tıklanan videonun kendi adresi, sekmede yakalanan diğer akışlardan önceliklidir
      if (body.video_src) body.media_candidates = [];
    }
  } else {
    return;
  }

  let result = await postToDesktop("/api/add", body);
  if (result.offline) {
    if (tab) chrome.tabs.update(tab.id, { url: "fastdl://start" }).catch(() => {});
    result = await postToDesktop("/api/add", body, 25000);
  }
  if (!result.success) showBadgeResult("error");
});

// 5. IDM Download Capture via chrome.downloads.onDeterminingFilename
if (chrome.downloads && chrome.downloads.onDeterminingFilename) {
  chrome.downloads.onDeterminingFilename.addListener((item, suggest) => {
    let suggestCalled = false;
    const safeSuggest = () => {
      if (!suggestCalled) {
        suggestCalled = true;
        try {
          suggest();
        } catch (e) {}
      }
    };

    const targetUrl = item.finalUrl || item.url || "";

    // Skip non-http(s) URLs (blob:, data:, file:, chrome-extension:)
    if (!/^https?:\/\//i.test(targetUrl)) {
      safeSuggest();
      return false;
    }

    // Skip local desktop server URLs
    if (targetUrl.startsWith(SERVER_URL) || targetUrl.startsWith("http://localhost:48123")) {
      safeSuggest();
      return false;
    }

    // Skip downloads created by this extension itself
    if (
      item.byExtensionId === chrome.runtime.id ||
      ownDownloadIds.has(item.id) ||
      ownDownloadUrls.has(item.url) ||
      ownDownloadUrls.has(item.finalUrl)
    ) {
      safeSuggest();
      return false;
    }

    (async () => {
      try {
        const storage = await chrome.storage.local.get({
          captureEnabled: true,
          captureExtensions: DEFAULT_CAPTURE_EXTENSIONS
        });

        if (!storage.captureEnabled) {
          safeSuggest();
          return;
        }

        const extList = Array.isArray(storage.captureExtensions)
          ? storage.captureExtensions
          : String(storage.captureExtensions || "")
              .split(/\s+/)
              .filter(Boolean);
        const extSet = new Set(extList.map((e) => String(e).toLowerCase().replace(/^\./, "")));

        const ext = resolveDownloadExtension(item);
        if (!ext || !extSet.has(ext)) {
          safeSuggest();
          return;
        }

        // Ping /api/status with ~800ms timeout
        const online = await isDesktopOnline(800);
        if (!online) {
          safeSuggest();
          return;
        }

        const cookies = await getCookiesString(targetUrl);
        const basename = getBasename(item.filename) || extractFilenameFromUrl(targetUrl);
        const fileSize =
          typeof item.totalBytes === "number" && item.totalBytes > 0
            ? item.totalBytes
            : typeof item.fileSize === "number" && item.fileSize > 0
            ? item.fileSize
            : -1;

        const addCtrl = new AbortController();
        const addTimer = setTimeout(() => addCtrl.abort(), 2000);
        const addResp = await fetch(`${SERVER_URL}/api/add`, {
          method: "POST",
          headers: { "Content-Type": "application/json" },
          body: JSON.stringify({
            url: targetUrl,
            page_url: item.referrer || "",
            referrer: item.referrer || "",
            filename: basename,
            mime: item.mime || "",
            file_size: fileSize,
            cookies: cookies,
            user_agent: navigator.userAgent,
            title: basename || "",
            source: "capture",
            video_src: "",
            media_candidates: []
          }),
          signal: addCtrl.signal
        });
        clearTimeout(addTimer);

        if (!addResp.ok) {
          safeSuggest();
          return;
        }

        const addData = await addResp.json();
        if (addData && addData.success) {
          capturedDownloadIds.add(item.id);
          safeSuggest();
          chrome.downloads.cancel(item.id, () => {
            const _ignore = chrome.runtime.lastError;
            chrome.downloads.erase({ id: item.id }, () => {
              const _ignore2 = chrome.runtime.lastError;
            });
          });
          chrome.downloads.erase({ id: item.id }, () => {
            const _ignore = chrome.runtime.lastError;
          });
          startMonitoring();
          setTimeout(() => capturedDownloadIds.delete(item.id), 10000);
        } else {
          safeSuggest();
        }
      } catch (err) {
        safeSuggest();
      }
    })();

    return true;
  });
}

// 6. Chrome Direct Download Listener
if (chrome.downloads && chrome.downloads.onChanged) {
  chrome.downloads.onChanged.addListener(async (delta) => {
    const state = delta.state && delta.state.current;
    if (state !== "complete" && state !== "interrupted") return;
    await stateReady;
    // Yalnızca eklentinin başlattığı indirmeler rozeti değiştirir
    if (!ownDownloadIds.delete(delta.id)) return;
    persistState();
    showBadgeResult(state === "complete" ? "done" : "error");
  });
}

// 7. Media Sniffer via chrome.webRequest.onHeadersReceived
if (chrome.webRequest && chrome.webRequest.onHeadersReceived) {
  chrome.webRequest.onHeadersReceived.addListener(
    (details) => {
      if (details.tabId < 0) return;
      const url = details.url || "";
      if (!/^https?:\/\//i.test(url)) return;
      if (url.startsWith(SERVER_URL) || url.startsWith("http://localhost:48123")) return;
      if (details.statusCode && details.statusCode >= 400) return;

      let parsedUrl;
      try {
        parsedUrl = new URL(url);
      } catch (e) {
        return;
      }

      const pathnameLower = parsedUrl.pathname.toLowerCase();
      const urlLower = url.toLowerCase();

      // Extract Content-Type, Content-Length, and Content-Range
      let contentType = "";
      let contentLength = -1;
      let contentRangeTotal = -1;

      if (Array.isArray(details.responseHeaders)) {
        for (const h of details.responseHeaders) {
          const name = (h.name || "").toLowerCase();
          const val = h.value || "";
          if (name === "content-type") {
            contentType = val.toLowerCase().split(";")[0].trim();
          } else if (name === "content-length") {
            const parsed = parseInt(val, 10);
            if (!isNaN(parsed) && parsed >= 0) {
              contentLength = parsed;
            }
          } else if (name === "content-range") {
            const m = val.match(/\/(\d+)\s*$/);
            if (m) {
              const total = parseInt(m[1], 10);
              if (!isNaN(total) && total > 0) {
                contentRangeTotal = total;
              }
            }
          }
        }
      }

      // Parçalı akışların tek tek segmentlerini atla (alan adı veya sorgu değil, yalnızca yol)
      if (SEGMENT_PATH_RE.test(parsedUrl.pathname) || contentType.includes("video/mp2t")) {
        return;
      }

      let mediaType = null;
      const isHls =
        pathnameLower.endsWith(".m3u8") ||
        urlLower.includes(".m3u8") ||
        contentType.includes("mpegurl");
      const isDash =
        pathnameLower.endsWith(".mpd") ||
        urlLower.includes(".mpd") ||
        contentType.includes("dash+xml");

      if (isHls) {
        mediaType = "hls";
      } else if (isDash) {
        mediaType = "dash";
      } else {
        const isProgressiveVideoAudio =
          contentType.startsWith("video/") ||
          contentType.startsWith("audio/") ||
          /\.(mp4|webm|m4a|mp3)$/i.test(pathnameLower);

        if (!isProgressiveVideoAudio) return;

        // Ignore responses with content-length < 300KB for progressive types
        if (contentLength >= 0 && contentLength < MIN_PROGRESSIVE_BYTES) {
          return;
        }

        if (contentType === "video/mp4" || pathnameLower.endsWith(".mp4")) {
          mediaType = "mp4";
        } else if (contentType === "video/webm" || pathnameLower.endsWith(".webm")) {
          mediaType = "webm";
        } else if (
          contentType.startsWith("audio/") ||
          pathnameLower.endsWith(".m4a") ||
          pathnameLower.endsWith(".mp3")
        ) {
          mediaType = "audio";
        } else {
          mediaType = "other";
        }
      }

      const effectiveSize = Math.max(contentLength, contentRangeTotal, -1);
      const dedupKey = `${parsedUrl.origin}${parsedUrl.pathname}`;

      let tabMap = tabMediaMap.get(details.tabId);
      if (!tabMap) {
        tabMap = new Map();
        tabMediaMap.set(details.tabId, tabMap);
      }

      const existing = tabMap.get(dedupKey);
      const maxSize = existing ? Math.max(existing.size, effectiveSize) : effectiveSize;

      if (existing) {
        tabMap.delete(dedupKey);
      } else if (tabMap.size >= MAX_CANDIDATES_PER_TAB) {
        const oldestKey = tabMap.keys().next().value;
        tabMap.delete(oldestKey);
      }

      tabMap.set(dedupKey, {
        url: url,
        type: mediaType,
        content_type: contentType || "",
        size: maxSize
      });
      persistState();
    },
    {
      urls: ["<all_urls>"],
      types: ["media", "xmlhttprequest", "other"]
    },
    ["responseHeaders"]
  );
}

// Clear a tab's media candidates on URL change or tab close
async function forgetTab(tabId) {
  await stateReady;
  tabMediaMap.delete(tabId);
  persistState();
}

if (chrome.tabs) {
  chrome.tabs.onUpdated.addListener((tabId, changeInfo) => {
    if (changeInfo && changeInfo.url) forgetTab(tabId);
  });

  chrome.tabs.onRemoved.addListener(forgetTab);
}

// Helper: Handle ADD_TO_IDM from content scripts
async function handleAddToIdm(payload, sender, waitMs) {
  const tab = sender && sender.tab;
  const isPanel = payload.source === "video_panel";
  const { with_cookies: withCookies, ...body } = payload;
  body.url = payload.url || (tab && tab.url) || "";

  if (isPanel || withCookies) {
    body.cookies =
      (await getCookiesString(payload.page_url || body.url)) || (await getCookiesString(body.url));
    body.user_agent = navigator.userAgent;
  }
  if (isPanel) {
    body.title = payload.title || (tab && tab.title) || "";
    if (!(payload.media_candidates || []).length && tab) {
      body.media_candidates = await getTabCandidates(tab.id);
    }
  }
  return postToDesktop("/api/add", body, waitMs);
}

// 8. Listen to messages from content scripts and popup
chrome.runtime.onMessage.addListener((msg, sender, sendResponse) => {
  if (!msg || !msg.action) return false;

  if (msg.action === "START_MONITORING" || msg.action === "DOWNLOAD_STARTED") {
    startMonitoring();
    sendResponse({ success: true });
    return false;
  }

  if (msg.action === "GET_MEDIA_CANDIDATES") {
    const tabId = sender && sender.tab ? sender.tab.id : -1;
    getTabCandidates(tabId).then((candidates) => sendResponse({ success: true, candidates }));
    return true;
  }

  if (msg.action === "ADD_TO_IDM") {
    handleAddToIdm(msg.payload || {}, sender, msg.waitMs || 0).then(sendResponse);
    return true;
  }

  // Popup kapansa bile uygulama açılınca indirmeyi ekler
  if (msg.action === "ADD_ITEM_WHEN_ONLINE") {
    postToDesktop("/api/items/add", msg.body, 25000).then((result) => {
      if (!result.success) showBadgeResult("error");
      sendResponse(result);
    });
    return true;
  }

  if (msg.action === "DOWNLOAD_DIRECT_URL") {
    // Sanitize filename
    let safeFilename = (msg.filename || "Video.mp4")
      .replace(/[\\/:*?"<>|]/g, "_")
      .trim();
    if (!safeFilename.toLowerCase().endsWith(".mp4")) {
      safeFilename += ".mp4";
    }

    const startDirectDownload = () => {
      chrome.action.setIcon({ path: DOWNLOADING_ICON });
      chrome.action.setBadgeText({ text: "DL" });
      chrome.action.setBadgeBackgroundColor({ color: "#3f3f46" });

      ownDownloadUrls.add(msg.url);
      setTimeout(() => ownDownloadUrls.delete(msg.url), 15000);

      chrome.downloads.download(
        {
          url: msg.url,
          filename: safeFilename,
          saveAs: msg.saveAs === true
        },
        (downloadId) => {
          if (typeof downloadId === "number") {
            ownDownloadIds.add(downloadId);
            persistState();
          }
          if (chrome.runtime.lastError) {
            sendResponse({ success: false, error: chrome.runtime.lastError.message });
          } else {
            sendResponse({ success: true, downloadId });
          }
        }
      );
    };

    // Preflight check to prevent saving 410 / HTML error pages
    fetch(msg.url, { method: "HEAD" })
      .then((resp) => {
        const ct = (resp.headers.get("content-type") || "").toLowerCase();
        if (resp.status === 410 || resp.status === 403 || ct.includes("text/html")) {
          console.warn("[FVD] Stream URL returned error status or HTML:", resp.status, ct);
          sendResponse({ success: false, error: "IP_MISMATCH_410", status: resp.status });
          return;
        }
        startDirectDownload();
      })
      .catch(() => {
        // Direct download fallback if HEAD blocked by CDN CORS
        startDirectDownload();
      });

    return true;
  }
});
