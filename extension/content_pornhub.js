// FastDL Studio - Pornhub Content Script
(function () {
  let lastInjectedUrl = "";
  let cachedStreams = [];
  let isFetchingStreams = false;

  const ico = (d) => `<svg class="fvd-ico" viewBox="0 0 24 24" aria-hidden="true">${d}</svg>`;
  const I_CHECK = ico('<path d="M20 6 9 17l-5-5"/>');
  const I_ALERT = ico('<circle cx="12" cy="12" r="9"/><path d="M12 8v5M12 16.5v.01"/>');
  const I_INFO = ico('<circle cx="12" cy="12" r="9"/><path d="M12 11v5M12 7.5v.01"/>');
  const I_X = ico('<path d="M18 6 6 18M6 6l12 12"/>');
  const I_DL = ico('<path d="M12 4v11M7 11l5 5 5-5M5 20h14"/>');
  const I_CHEV = ico('<path d="m6 9 6 6 6-6"/>');
  const I_PLAY = ico('<path d="M7 5v14l12-7z"/>');
  const I_SAVE = ico('<path d="M12 4v11M7 11l5 5 5-5M5 20h14"/>');
  const I_STAR = ico('<path d="m12 3 2.7 5.6 6.1.9-4.4 4.3 1 6.1L12 17l-5.4 2.9 1-6.1L3.2 9.5l6.1-.9z"/>');
  const I_FILM = ico('<rect x="3" y="5" width="18" height="14" rx="2"/><path d="M3 9h18M3 15h18M8 5v14M16 5v14"/>');
  const I_TV = ico('<rect x="3" y="5" width="18" height="12" rx="2"/><path d="M8 21h8M12 17v4"/>');
  const I_PHONE = ico('<rect x="7" y="3" width="10" height="18" rx="2"/><path d="M11 18h2"/>');
  const I_BOLT = ico('<path d="M13 3 5 14h6l-1 7 8-11h-6z"/>');
  const I_OPEN = ico('<path d="M14 4h6v6M20 4 10 14M18 14v5a1 1 0 0 1-1 1H5a1 1 0 0 1-1-1V7a1 1 0 0 1 1-1h5"/>');
  const I_MUSIC = ico('<path d="M9 18V6l10-2v12"/><circle cx="6.5" cy="18" r="2.5"/><circle cx="16.5" cy="16" r="2.5"/>');
  const I_MON = ico('<rect x="3" y="4" width="18" height="12" rx="2"/><path d="M8 20h8M12 16v4"/>');

  // 1. Strict Ad Filter
  function isAdUrl(url) {
    if (!url) return true;
    const lower = url.toLowerCase();
    return lower.includes("/ads/") ||
           lower.includes("trafficjunky") ||
           lower.includes("doubleclick") ||
           lower.includes("preroll") ||
           lower.includes("delivery.phncdn.com") ||
           lower.includes("ad_network") ||
           lower.includes("commercial");
  }

  // 2. Video Title Extractor
  function getVideoTitle() {
    const el = document.querySelector("h1.title span") ||
               document.querySelector("h1.title") ||
               document.querySelector(".inlineFree") ||
               document.querySelector(".video-wrapper h1");
    let text = el ? el.textContent : document.title;
    text = (text || "Pornhub_Video")
      .replace(/\s*-\s*Pornhub\.com.*/i, "")
      .replace(/[\\/:*?"<>|]/g, "_")
      .replace(/\s+/g, " ")
      .trim();
    return text || "Pornhub_Video";
  }

  // 3. Helper to Parse Media Array (extract genuine MP4 streams)
  function parseMediaArray(items) {
    if (!Array.isArray(items)) return [];
    const streams = [];
    for (const item of items) {
      if (!item || !item.videoUrl || typeof item.videoUrl !== "string") continue;
      // Skip if it's get_media URL itself
      if (item.videoUrl.includes("/get_media") || item.videoUrl.includes("media_definitions")) continue;
      // Skip preroll and ads
      if (item.is_preroll || item.type === "preroll" || item.is_ad) continue;
      if (item._meta && item._meta.duration && item._meta.duration < 45) continue;
      if (isAdUrl(item.videoUrl)) continue;

      const cleanUrl = item.videoUrl.replace(/\\\//g, "/").replace(/\\/g, "");
      const isHls = cleanUrl.includes(".m3u8") || cleanUrl.includes("/hls/") || (item.format && item.format.toLowerCase() === "hls");
      const format = isHls ? "hls" : "mp4";

      let height = parseInt(item.height || 0, 10);
      let qStr = item.quality ? String(item.quality).trim() : "";
      if (!height && qStr) {
        const m = qStr.match(/(\d+)/);
        if (m) height = parseInt(m[1], 10);
      }
      if (!qStr && height) {
        qStr = `${height}p`;
      }
      if (qStr && !qStr.toLowerCase().endsWith("p") && !isNaN(parseInt(qStr, 10))) {
        qStr = `${qStr}p`;
      }
      if (!qStr) qStr = height ? `${height}p` : "1080p";
      if (!height) height = 1080;

      streams.push({
        quality: qStr,
        height: height,
        format: format,
        isHls: isHls,
        url: cleanUrl,
        duration: item._meta ? item._meta.duration : 0,
        title: item._meta ? item._meta.title : ""
      });
    }
    return streams;
  }

  // 4. Listen for streams discovered by pornhub_hook.js (MAIN world)
  let mainWorldStreams = [];
  function handleIncomingStreams(raw) {
    let items = raw;
    if (typeof raw === "string") {
      try { items = JSON.parse(raw); } catch (e) { items = []; }
    }
    if (Array.isArray(items) && items.length > 0) {
      const parsed = parseMediaArray(items);
      if (parsed.length > 0) {
        mainWorldStreams = items;
        // Don't let a short intro overwrite long video streams
        const hasLong = parsed.some(s => s.duration >= 45);
        const cachedHasLong = cachedStreams.some(s => s.duration >= 45);
        if (hasLong || !cachedHasLong) {
          cachedStreams = parsed;
        }
      }
    }
  }

  document.addEventListener("FVD_PH_STREAMS_READY", (e) => {
    handleIncomingStreams(e.detail);
  });

  window.addEventListener("message", (e) => {
    if (e.source !== window) return; // reklam çerçevelerinden gelen mesajları yok say
    if (e.data && e.data.type === "FVD_PH_STREAMS_READY") {
      handleIncomingStreams(e.data.payload);
    }
  });

  // 5. Extract /video/get_media URL from DOM scripts (Must have query parameters)
  function findGetMediaUrl() {
    const scripts = document.querySelectorAll("script");
    for (const s of scripts) {
      const text = s.textContent || "";
      if (text.includes("video/get_media?") || text.includes("video\\/get_media?")) {
        const m = text.match(/https?:\\?\/\\?\/[^"'`\s]+video\\?\/get_media\?[^"'`\s]+/i) ||
                  text.match(/["'](\\?\/video\\?\/get_media\?[^"']+)["']/i);
        if (m) {
          let u = (m[1] || m[0]).replace(/\\\//g, "/").replace(/\\/g, "");
          if (u.startsWith("/")) {
            u = window.location.origin + u;
          }
          return u;
        }
      }
    }
    return null;
  }

  // 6. Fetch /video/get_media endpoint (Safe JSON check)
  async function fetchGetMedia(getMediaUrl) {
    if (!getMediaUrl || !getMediaUrl.includes("?")) return [];
    try {
      const resp = await fetch(getMediaUrl, {
        headers: { "Accept": "application/json, text/plain, */*" }
      });
      if (!resp.ok) return [];
      const ct = resp.headers.get("content-type") || "";
      if (!ct.includes("json")) return [];
      const data = await resp.json();
      if (Array.isArray(data)) {
        return parseMediaArray(data);
      }
    } catch (e) {}
    return [];
  }

  // 7. Parse qualityItems & flashvars directly from scripts
  function extractFlashvarsDefinitions() {
    const streams = [];
    const scripts = document.querySelectorAll("script");
    for (const s of scripts) {
      const text = s.textContent || "";

      // A. qualityItems_*
      if (text.includes("qualityItems_")) {
        const qiMatch = text.match(/var\s+qualityItems_\w+\s*=\s*(\[[\s\S]+?\]);/);
        if (qiMatch) {
          try {
            const arr = JSON.parse(qiMatch[1]);
            if (Array.isArray(arr)) {
              for (const item of arr) {
                const u = item.url || item.videoUrl;
                if (u && typeof u === "string") {
                  streams.push(...parseMediaArray([{
                    videoUrl: u,
                    quality: item.quality || item.text,
                    format: "mp4"
                  }]));
                }
              }
            }
          } catch (e) {}
        }
      }

      // B. flashvars_*
      if (text.includes("mediaDefinitions") || text.includes("flashvars_")) {
        function getDefs(obj) {
          if (!obj || !obj.mediaDefinitions) return [];
          let d = obj.mediaDefinitions;
          if (typeof d === "string") {
            try { d = JSON.parse(d); } catch (e) { d = []; }
          }
          return Array.isArray(d) ? d : [];
        }

        const regex = /var\s+flashvars_\w+\s*=\s*({[\s\S]+?});\s*(?:var|<\/script>|\n)/g;
        let fvMatch;
        while ((fvMatch = regex.exec(text)) !== null) {
          try {
            const fv = JSON.parse(fvMatch[1]);
            if (fv.is_preroll || fv.type === "preroll" || fv.is_ad) continue;
            const duration = parseInt(fv.video_duration || 0, 10);
            if (duration > 0 && duration < 45) continue;

            const defs = getDefs(fv);
            if (defs.length > 0) {
              const meta = { duration: duration, title: fv.video_title || "" };
              defs.forEach(m => { if (m) m._meta = meta; });
              streams.push(...parseMediaArray(defs));
            }
          } catch (e) {}
        }

        if (streams.length === 0) {
          const singleMatch = text.match(/var\s+flashvars_\w+\s*=\s*({[\s\S]+?});/);
          if (singleMatch) {
            try {
              const fv = JSON.parse(singleMatch[1]);
              if (!fv.is_preroll && fv.type !== "preroll" && !fv.is_ad) {
                const duration = parseInt(fv.video_duration || 0, 10);
                if (duration === 0 || duration >= 45) {
                  const defs = getDefs(fv);
                  if (defs.length > 0) {
                    const meta = { duration: duration, title: fv.video_title || "" };
                    defs.forEach(m => { if (m) m._meta = meta; });
                    streams.push(...parseMediaArray(defs));
                  }
                }
              }
            } catch (e) {}
          }
        }
      }
    }

    // Step C: Fallback to DOM <video> element if playing
    const vEl = document.querySelector("video");
    if (vEl && vEl.src && vEl.src.startsWith("http") && !isAdUrl(vEl.src)) {
      const dur = vEl.duration || 0;
      if (dur === 0 || dur >= 45) {
        streams.push({
          quality: "1080p",
          height: 1080,
          format: vEl.src.includes(".m3u8") ? "hls" : "mp4",
          isHls: vEl.src.includes(".m3u8"),
          url: vEl.src,
          duration: dur,
          title: getVideoTitle()
        });
      }
    }

    return streams;
  }

  // 8. Unified Stream Resolver (No Ads, Real Videos Only)
  async function getStreams(forceRefresh = false) {
    if (cachedStreams.length > 0 && !forceRefresh) {
      // If cachedStreams has genuine video (duration >= 45 or no short clips), return it
      const hasOnlyAds = cachedStreams.every(s => s.duration > 0 && s.duration < 45);
      if (!hasOnlyAds) {
        return cachedStreams;
      }
    }

    // Trigger main world probe from pornhub_hook.js
    document.dispatchEvent(new CustomEvent("FVD_PH_REQUEST_PROBE"));

    if (mainWorldStreams.length > 0) {
      const parsed = parseMediaArray(mainWorldStreams);
      const genuine = parsed.filter(s => s.duration === 0 || s.duration >= 45);
      if (genuine.length > 0) {
        cachedStreams = genuine;
        return cachedStreams;
      }
    }

    isFetchingStreams = true;
    let results = [];

    try {
      // Step 1: Script extraction (qualityItems & flashvars)
      results = extractFlashvarsDefinitions();

      // Step 2: Fetch get_media if valid URL with query parameters
      if (results.length === 0) {
        const getMediaUrl = findGetMediaUrl();
        if (getMediaUrl && getMediaUrl.includes("?")) {
          results = await fetchGetMedia(getMediaUrl);
        }
      }

      // Filter out any ad URLs and ensure valid URLs
      const validStreams = results.filter(s => s.url && s.url.startsWith("http") && !isAdUrl(s.url));

      // Discard short ad clips (< 45s) if any longer stream exists
      const hasLong = validStreams.some(s => s.duration >= 45);
      const filtered = hasLong ? validStreams.filter(s => s.duration === 0 || s.duration >= 45) : validStreams;

      // Deduplicate
      const unique = [];
      const seen = new Set();
      for (const s of filtered) {
        if (!seen.has(s.url)) {
          seen.add(s.url);
          unique.push(s);
        }
      }

      // Prioritize MP4 formats, then sort by resolution descending (1080p > 720p > 480p > 240p)
      unique.sort((a, b) => {
        if (a.format === "mp4" && b.format !== "mp4") return -1;
        if (a.format !== "mp4" && b.format === "mp4") return 1;
        return (b.height || 0) - (a.height || 0);
      });

      if (unique.length > 0) {
        cachedStreams = unique;
      }
    } finally {
      isFetchingStreams = false;
    }

    return cachedStreams;
  }

  // 8. Get Best Stream Matching Desired Quality
  // 8. Get Best Stream Matching Desired Quality
  async function getBestStream(desiredQuality = "best", forceDirectMp4 = false) {
    const streams = await getStreams();
    if (streams.length === 0) return null;

    const realMp4 = streams.filter(s => !s.isHls && !s.url.includes(".m3u8"));
    const hls = streams.filter(s => s.isHls || s.url.includes(".m3u8"));

    let pool = streams;
    if (forceDirectMp4) {
      pool = realMp4.length > 0 ? realMp4 : [];
    } else {
      // Prioritize direct MP4 over HLS playlists
      pool = realMp4.length > 0 ? realMp4 : hls;
    }
    if (pool.length === 0) return null;

    if (desiredQuality === "best") {
      return pool[0];
    }

    const targetHeight = parseInt(desiredQuality, 10);
    if (targetHeight) {
      const exact = pool.find(s => s.height === targetHeight);
      if (exact) return exact;

      // Find closest resolution
      const sorted = [...pool].sort((a, b) => Math.abs(a.height - targetHeight) - Math.abs(b.height - targetHeight));
      return sorted[0];
    }

    return pool[0];
  }

  // 9. Toast Notification
  function showToast(title, message, type = "success") {
    let container = document.getElementById("fvd-ph-toast-container");
    if (!container) {
      container = document.createElement("div");
      container.id = "fvd-ph-toast-container";
      container.className = "fvd-ph-toast-container";
      document.body.appendChild(container);
    }

    const toast = document.createElement("div");
    toast.className = `fvd-ph-toast fvd-ph-toast-${type}`;

    const iconMap = {
      success: I_CHECK,
      play: I_PLAY,
      download: I_SAVE,
      error: I_ALERT,
      warning: I_INFO
    };

    toast.innerHTML = `
      <div class="fvd-ph-toast-icon">${iconMap[type] || I_INFO}</div>
      <div class="fvd-ph-toast-body">
        <div class="fvd-ph-toast-title"></div>
        <div class="fvd-ph-toast-desc"></div>
      </div>
      <div class="fvd-ph-toast-close">${I_X}</div>
    `;

    toast.querySelector(".fvd-ph-toast-title").textContent = title;
    toast.querySelector(".fvd-ph-toast-desc").textContent = message;
    toast.querySelector(".fvd-ph-toast-close").addEventListener("click", () => {
      toast.style.opacity = "0";
      toast.style.transform = "translateY(-10px)";
      setTimeout(() => toast.remove(), 300);
    });

    container.appendChild(toast);

    setTimeout(() => {
      if (toast.parentElement) {
        toast.style.opacity = "0";
        toast.style.transform = "translateY(-10px)";
        setTimeout(() => toast.remove(), 300);
      }
    }, 5000);
  }

  // 10. Check Stream Status (Detects IP Mismatch 410 or ISP Block)
  async function checkStreamStatus(url) {
    try {
      const controller = new AbortController();
      const timeoutId = setTimeout(() => controller.abort(), 2500);
      const resp = await fetch(url, {
        method: "HEAD",
        signal: controller.signal
      });
      clearTimeout(timeoutId);
      const ct = (resp.headers.get("content-type") || "").toLowerCase();
      if (resp.status === 410 || resp.status === 403 || ct.includes("text/html")) {
        return { ok: false, status: resp.status, reason: "410_IP_MISMATCH" };
      }
      return { ok: true, status: resp.status };
    } catch (e) {
      return { ok: true, status: 0 };
    }
  }

  // 11. Action: Open Clean MP4 in New Tab (Bypasses Ads)
  async function handleOpenInNewTab(desiredQuality = "best") {
    showToast("Akış Hazırlanıyor...", "Reklamlar atlanıyor, ana video bağlantısı alınıyor...", "play");
    // Try to get a true progressive MP4 first
    let stream = await getBestStream(desiredQuality, true);

    if (!stream) {
      // If no progressive MP4, get any stream
      stream = await getBestStream(desiredQuality, false);
    }

    if (!stream || !stream.url) {
      showToast(
        "Video Akışı Bekleniyor...",
        "Lütfen sayfadaki videoyu 1 kez oynatıp tekrar tıklayın veya FastDL motorunu kullanın.",
        "warning"
      );
      return;
    }

    // If stream is an HLS .m3u8 playlist, desktop Chrome cannot open it raw
    if (stream.isHls || stream.url.includes(".m3u8")) {
      showToast(
        "HLS Parçalı Akış Tespit Edildi",
        "Bu video HLS akışıdır. Doğrudan FastDL masaüstü motoruyla tam 1080p MP4 olarak indiriliyor...",
        "download"
      );
      handleDownloadDesktop("En İyi Kalite (Oto MP4)");
      return;
    }

    // Check reachability
    const status = await checkStreamStatus(stream.url);
    if (!status.ok && status.reason === "410_IP_MISMATCH") {
      showToast(
        "Tarayıcı VPN Çakışması (410)!",
        "Chrome'daki eski VPN eklentisini kapatıp F5 yapın. Cloudflare WARP zaten açık olduğu için video doğrudan açılacaktır.",
        "error"
      );
      return;
    }

    // Open genuine clean MP4 in new tab
    window.open(stream.url, "_blank");
    showToast(
      `${stream.quality || "En İyi"} Kalitede Açıldı!`,
      "Videonun orijinal bağlantısı açıldı. Sağ tıklayıp 'Videoyu Farklı Kaydet...' ile kaydedebilirsiniz.",
      "play"
    );
  }

  // 12. Action: Direct Chrome Browser Download (Bypasses Ads)
  async function handleDownloadBrowser(desiredQuality = "best") {
    showToast("İndirme Başlatılıyor...", "Reklamlar atlanıyor, video hazırlanıyor...", "download");
    // Try to get a true progressive MP4 first
    let stream = await getBestStream(desiredQuality, true);

    if (!stream) {
      // Fallback to any stream
      stream = await getBestStream(desiredQuality, false);
    }

    // Modern Pornhub 1080p/720p streams are HLS (.m3u8). Chrome cannot download these directly as single MP4s.
    // Seamlessly forward to the FastDL desktop engine:
    if (!stream || stream.isHls || (stream.url && stream.url.includes(".m3u8"))) {
      showToast(
        "İndirme Başlatıldı!",
        `${(stream && stream.quality) || "Full HD"} kalitesinde indiriliyor, İndirilenler klasörünüze kaydedilecek...`,
        "download"
      );
      handleDownloadDesktop(stream ? stream.quality : "En İyi Kalite (Oto MP4)", stream);
      return;
    }

    // Pre-flight check
    const status = await checkStreamStatus(stream.url);
    if (!status.ok && status.reason === "410_IP_MISMATCH") {
      showToast(
        "İndirme Başlatıldı!",
        "Masaüstü motoruyla tam kalitede indiriliyor...",
        "download"
      );
      handleDownloadDesktop(stream.quality, stream);
      return;
    }

    const title = getVideoTitle();
    const filename = `${title} [${stream.quality || "Video"}].mp4`;

    chrome.runtime.sendMessage({
      action: "DOWNLOAD_DIRECT_URL",
      url: stream.url,
      filename: filename,
      saveAs: false
    }, (resp) => {
      if (chrome.runtime.lastError || (resp && !resp.success)) {
        handleDownloadDesktop(stream.quality, stream);
      } else {
        showToast(
          "İndirme Başlatıldı!",
          `${stream.quality || "1080p"} kalitesinde doğrudan İndirilenler klasörünüze kaydediliyor...`,
          "download"
        );
      }
    });
  }

  // 12. Action: Desktop Engine Download
  async function handleDownloadDesktop(quality = "En İyi Kalite (Oto MP4)", streamObj = null) {
    const targetUrl = window.location.href;
    const streamUrl = (streamObj && streamObj.url) ? streamObj.url : "";
    const title = (streamObj && streamObj.title) ? streamObj.title : getVideoTitle();

    const payload = {
      url: targetUrl,
      stream_url: streamUrl,
      title: title,
      quality: quality,
      auto_start: true,
      open_window: false,
      source: "extension",
      with_cookies: true
    };
    const resp = await fastdlBridge.send(payload, () =>
      showToast("FastDL Studio açılıyor...", "Uygulama açılınca video eklenecek.", "warning")
    );

    if (resp.success) {
      showToast(
        "İndirme Başlatıldı!",
        `${quality || "Full HD"} kalitesinde masaüstü motoruyla indiriliyor...`,
        "success"
      );
    } else {
      showToast("İndirme eklenemedi", resp.error || "Bilinmeyen hata", "error");
    }
  }

  // 13. Inject Toolbar Button on Video Page
  function injectPornhubButton() {
    if (!window.location.pathname.includes("view_video.php") && !window.location.search.includes("viewkey=")) {
      return;
    }

    if (document.getElementById("fvd-ph-download-btn")) {
      return;
    }

    const targets = [
      document.querySelector(".userActions"),
      document.querySelector(".video-actions-menu"),
      document.querySelector("#video-action-tabs"),
      document.querySelector(".ratingTab"),
      document.querySelector("#player"),
      document.querySelector(".video-wrapper")
    ];

    const targetEl = targets.find(t => t !== null) || document.body;
    if (!targetEl) return;

    // Pre-fetch streams immediately so they are ready on click
    getStreams(true);

    const btnWrapper = document.createElement("div");
    btnWrapper.id = "fvd-ph-download-btn";
    btnWrapper.className = "fvd-ph-wrapper";

    btnWrapper.innerHTML = `
      <div class="fvd-ph-btn-group">
        <button class="fvd-ph-btn fvd-ph-btn-play" title="Reklamsız ana videoyu yeni sekmede aç, oynat ve sağ tıkla kaydet">
          <span class="fvd-ph-icon">${I_PLAY}</span>
          <span class="fvd-ph-text">Yeni Sekmede Oynat / Kaydet</span>
        </button>
        <button class="fvd-ph-btn fvd-ph-btn-dl" title="Videoyu doğrudan Chrome ile bilgisayara indir">
          <span class="fvd-ph-icon">${I_SAVE}</span>
          <span class="fvd-ph-text">İndir</span>
        </button>
        <button class="fvd-ph-btn fvd-ph-btn-arrow" title="Çözünürlük ve Format Seçenekleri">
          <span class="fvd-arrow-icon">${I_CHEV}</span>
        </button>
      </div>

      <div class="fvd-ph-dropdown" style="display: none;">
        <div class="fvd-ph-dropdown-section">
          <div class="fvd-ph-dropdown-header"><span class="fvd-ph-item-icon">${I_PLAY}</span>YENİ SEKMEDE OYNAT & KAYDET</div>
          <div class="fvd-ph-dropdown-item" data-action="tab" data-quality="best"><span class="fvd-ph-item-icon">${I_STAR}</span><span>En İyi Kalite (Oto MP4)</span></div>
          <div class="fvd-ph-dropdown-item" data-action="tab" data-quality="1080p"><span class="fvd-ph-item-icon">${I_FILM}</span><span>Full HD (1080p)</span></div>
          <div class="fvd-ph-dropdown-item" data-action="tab" data-quality="720p"><span class="fvd-ph-item-icon">${I_TV}</span><span>HD (720p)</span></div>
          <div class="fvd-ph-dropdown-item" data-action="tab" data-quality="480p"><span class="fvd-ph-item-icon">${I_PHONE}</span><span>SD (480p)</span></div>
        </div>

        <div class="fvd-ph-dropdown-section">
          <div class="fvd-ph-dropdown-header"><span class="fvd-ph-item-icon">${I_SAVE}</span>TARAYICIDAN DOĞRUDAN İNDİR (CHROME)</div>
          <div class="fvd-ph-dropdown-item" data-action="chrome" data-quality="best"><span class="fvd-ph-item-icon">${I_BOLT}</span><span>En İyi Kalite (Oto MP4)</span></div>
          <div class="fvd-ph-dropdown-item" data-action="chrome" data-quality="1080p"><span class="fvd-ph-item-icon">${I_FILM}</span><span>Full HD (1080p)</span></div>
          <div class="fvd-ph-dropdown-item" data-action="chrome" data-quality="720p"><span class="fvd-ph-item-icon">${I_TV}</span><span>HD (720p)</span></div>
          <div class="fvd-ph-dropdown-item" data-action="chrome" data-quality="480p"><span class="fvd-ph-item-icon">${I_PHONE}</span><span>SD (480p)</span></div>
        </div>

        <div class="fvd-ph-dropdown-section">
          <div class="fvd-ph-dropdown-header"><span class="fvd-ph-item-icon">${I_MON}</span>MASAÜSTÜ MOTORU (FASTDL STUDIO)</div>
          <div class="fvd-ph-dropdown-item" data-action="desktop" data-quality="En İyi Kalite (Oto MP4)"><span class="fvd-ph-item-icon">${I_OPEN}</span><span>FastDL Studio ile İndir (VPN / Proxy)</span></div>
          <div class="fvd-ph-dropdown-item" data-action="desktop" data-quality="MP3 Ses (320 kbps)"><span class="fvd-ph-item-icon">${I_MUSIC}</span><span>MP3 Ses (320 kbps)</span></div>
        </div>
      </div>
    `;

    const playBtn = btnWrapper.querySelector(".fvd-ph-btn-play");
    const dlBtn = btnWrapper.querySelector(".fvd-ph-btn-dl");
    const arrowBtn = btnWrapper.querySelector(".fvd-ph-btn-arrow");
    const dropdown = btnWrapper.querySelector(".fvd-ph-dropdown");

    // 1. Play Button Click -> Open Best MP4 in New Tab
    playBtn.addEventListener("click", (e) => {
      e.stopPropagation();
      dropdown.style.display = "none";
      handleOpenInNewTab("best");
    });

    // 2. Download Button Click -> Direct Chrome Download Best MP4
    dlBtn.addEventListener("click", (e) => {
      e.stopPropagation();
      dropdown.style.display = "none";
      handleDownloadBrowser("best");
    });

    // 3. Arrow Button Click -> Toggle Dropdown
    arrowBtn.addEventListener("click", (e) => {
      e.stopPropagation();
      dropdown.style.display = dropdown.style.display === "none" ? "block" : "none";
    });

    // 4. Dropdown Options Click
    dropdown.querySelectorAll(".fvd-ph-dropdown-item").forEach((item) => {
      item.addEventListener("click", (e) => {
        e.stopPropagation();
        dropdown.style.display = "none";
        const action = item.getAttribute("data-action");
        const quality = item.getAttribute("data-quality");

        if (action === "tab") {
          handleOpenInNewTab(quality);
        } else if (action === "chrome") {
          handleDownloadBrowser(quality);
        } else if (action === "desktop") {
          handleDownloadDesktop(quality);
        }
      });
    });

    // Close dropdown on outside click
    document.addEventListener("click", () => {
      dropdown.style.display = "none";
    });

    if (targetEl === document.body || targetEl.id === "player" || targetEl.classList.contains("video-wrapper")) {
      btnWrapper.classList.add("fvd-ph-floating");
      document.body.appendChild(btnWrapper);
    } else {
      targetEl.prepend(btnWrapper);
    }

    lastInjectedUrl = window.location.href;
  }

  // 14. Observer for SPA Navigation
  const observer = new MutationObserver(() => {
    if (window.location.href !== lastInjectedUrl) {
      const existing = document.getElementById("fvd-ph-download-btn");
      if (existing) existing.remove();
      cachedStreams = [];
      mainWorldStreams = [];
      lastInjectedUrl = window.location.href;
      setTimeout(injectPornhubButton, 1000);
    } else {
      if (!document.getElementById("fvd-ph-download-btn")) {
        injectPornhubButton();
      }
    }
  });

  observer.observe(document.body, { childList: true, subtree: true });
  setTimeout(injectPornhubButton, 1200);
})();
