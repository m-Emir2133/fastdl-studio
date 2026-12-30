// FastDL Studio - Universal IDM Video Panel Content Script
(function () {
  if (window.__fvdGenericInjected) return;
  window.__fvdGenericInjected = true;

  const EXCLUDED_HOSTS = [
    "youtube.com",
    "twitter.com",
    "x.com",
    "pornhub.com",
    "pornhubpremium.com"
  ];

  const host = (window.location.hostname || "").toLowerCase();
  if (EXCLUDED_HOSTS.some((h) => host === h || host.endsWith("." + h))) {
    return;
  }

  const svg = (d) => '<svg viewBox="0 0 24 24" aria-hidden="true">' + d + "</svg>";
  const SVG_CHECK = svg('<path d="M20 6 9 17l-5-5"/>');
  const SVG_ALERT = svg('<circle cx="12" cy="12" r="9"/><path d="M12 8v5M12 16.5v.01"/>');
  const SVG_INFO = svg('<circle cx="12" cy="12" r="9"/><path d="M12 11v5M12 7.5v.01"/>');
  const SVG_X = svg('<path d="M18 6 6 18M6 6l12 12"/>');
  const SVG_DL = svg('<path d="M12 4v11M7 11l5 5 5-5M5 20h14"/>');

  const MIN_WIDTH = 240;
  const MIN_HEIGHT = 135;
  const HIDE_DELAY_MS = 3000;

  const dismissedVideos = new WeakSet();
  const boundVideos = new WeakSet();
  const videoStates = new Map(); // video -> { panel, dlBtn, dlText, hideTimer, isVideoHovered, isPanelHovered, visible }

  // 1. Toast Notification Helper
  function showToast(title, message = "", type = "success") {
    if (!document.body) return;
    let container = document.getElementById("fvd-toast-container");
    if (!container) {
      container = document.createElement("div");
      container.id = "fvd-toast-container";
      container.className = "fvd-toast-container";
      document.body.appendChild(container);
    }

    const toast = document.createElement("div");
    toast.className = `fvd-toast fvd-toast-${type}`;

    const iconMap = {
      success: SVG_CHECK,
      error: SVG_ALERT,
      warning: SVG_INFO
    };

    toast.innerHTML = `
      <div class="fvd-toast-icon">${iconMap[type] || SVG_INFO}</div>
      <div class="fvd-toast-body">
        <div class="fvd-toast-title"></div>
        ${message ? '<div class="fvd-toast-desc"></div>' : ""}
      </div>
      <div class="fvd-toast-close">${SVG_X}</div>
    `;

    toast.querySelector(".fvd-toast-title").textContent = title;
    const descEl = toast.querySelector(".fvd-toast-desc");
    if (descEl && message) {
      descEl.textContent = message;
    }

    toast.querySelector(".fvd-toast-close").addEventListener("click", () => {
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
    }, 4000);
  }

  // 3. Check if a <video> is visible and larger than 240x135
  function isVideoVisibleAndLarge(video) {
    if (!video || !video.isConnected || dismissedVideos.has(video)) {
      return false;
    }
    const style = window.getComputedStyle(video);
    if (
      style.display === "none" ||
      style.visibility === "hidden" ||
      parseFloat(style.opacity) === 0
    ) {
      return false;
    }
    const rect = video.getBoundingClientRect();
    if (rect.width < MIN_WIDTH || rect.height < MIN_HEIGHT) {
      return false;
    }
    if (
      rect.bottom <= 0 ||
      rect.top >= window.innerHeight ||
      rect.right <= 0 ||
      rect.left >= window.innerWidth
    ) {
      return false;
    }
    return true;
  }

  // 4. Position floating panel at top-right corner of the video
  function updatePanelPosition(video, state) {
    if (!state || !state.panel) return;
    if (!isVideoVisibleAndLarge(video)) {
      hidePanelImmediate(state);
      return;
    }
    const rect = video.getBoundingClientRect();
    const panelRect = state.panel.getBoundingClientRect();
    const panelWidth = panelRect.width || 165;

    const top = Math.max(8, rect.top + 10);
    const left = Math.max(
      8,
      Math.min(window.innerWidth - panelWidth - 8, rect.right - panelWidth - 10)
    );

    state.panel.style.top = `${Math.round(top)}px`;
    state.panel.style.left = `${Math.round(left)}px`;
  }

  function clearHideTimer(state) {
    if (state && state.hideTimer) {
      clearTimeout(state.hideTimer);
      state.hideTimer = null;
    }
  }

  function hidePanelImmediate(state) {
    if (!state) return;
    clearHideTimer(state);
    state.visible = false;
    if (state.panel) {
      state.panel.classList.remove("fvd-idm-visible");
    }
  }

  function scheduleHide(video, delayMs = HIDE_DELAY_MS) {
    const state = videoStates.get(video);
    if (!state) return;
    clearHideTimer(state);
    state.hideTimer = setTimeout(() => {
      if (!state.isVideoHovered && !state.isPanelHovered) {
        state.visible = false;
        state.panel.classList.remove("fvd-idm-visible");
      }
    }, delayMs);
  }

  function showPanelForVideo(video) {
    if (!isVideoVisibleAndLarge(video)) return;
    let state = videoStates.get(video);
    if (!state) {
      state = createPanelForVideo(video);
      if (!state) return;
    }
    clearHideTimer(state);
    updatePanelPosition(video, state);
    state.visible = true;
    state.panel.classList.add("fvd-idm-visible");
    // Re-adjust position once width is rendered
    requestAnimationFrame(() => updatePanelPosition(video, state));
  }

  // 5. Handle Download Click on Panel
  async function handleDownloadClick(video, state) {
    if (!state || state.busy) return;
    state.busy = true;
    const originalText = state.dlText.textContent;
    state.dlText.textContent = "Ekleniyor...";

    try {
      let mediaCandidates = [];
      try {
        const candResp = await chrome.runtime.sendMessage({
          action: "GET_MEDIA_CANDIDATES"
        });
        if (candResp && Array.isArray(candResp.candidates)) {
          mediaCandidates = candResp.candidates;
        } else if (Array.isArray(candResp)) {
          mediaCandidates = candResp;
        }
      } catch (e) {}

      const currentSrc = video.currentSrc || video.src || "";
      const videoSrc = /^https?:\/\//i.test(currentSrc) ? currentSrc : "";

      const payload = {
        url: window.location.href,
        page_url: window.location.href,
        referrer: document.referrer || window.location.origin,
        filename: "",
        mime: "",
        file_size: -1,
        user_agent: navigator.userAgent,
        title:
          document.title ||
          video.getAttribute("title") ||
          video.getAttribute("aria-label") ||
          "",
        source: "video_panel",
        video_src: videoSrc,
        media_candidates: mediaCandidates
      };

      const resp = await fastdlBridge.send(payload, () =>
        showToast("FastDL Studio açılıyor...", "Uygulama açılınca video eklenecek.", "warning")
      );

      if (resp.success) {
        showToast("İndirme Yöneticisine eklendi", "", "success");
      } else {
        showToast("İndirme eklenemedi", resp.error || "Bilinmeyen hata", "error");
      }
    } finally {
      state.busy = false;
      state.dlText.textContent = originalText;
    }
  }

  // 6. Create Floating Panel DOM Element for a <video>
  function createPanelForVideo(video) {
    if (!document.body || dismissedVideos.has(video)) return null;

    const panel = document.createElement("div");
    panel.className = "fvd-idm-panel";

    const dlBtn = document.createElement("button");
    dlBtn.type = "button";
    dlBtn.className = "fvd-idm-dl-btn";
    dlBtn.title = "Bu videoyu İndirme Yöneticisi (IDM) ile indir";

    const dlIcon = document.createElement("span");
    dlIcon.className = "fvd-idm-dl-icon";
    dlIcon.innerHTML = SVG_DL;

    const dlText = document.createElement("span");
    dlText.className = "fvd-idm-dl-text";
    dlText.textContent = "Bu videoyu indir";

    dlBtn.appendChild(dlIcon);
    dlBtn.appendChild(dlText);

    const closeBtn = document.createElement("button");
    closeBtn.type = "button";
    closeBtn.className = "fvd-idm-close-btn";
    closeBtn.title = "Bu video için gizle";
    closeBtn.innerHTML = SVG_X;

    panel.appendChild(dlBtn);
    panel.appendChild(closeBtn);
    document.body.appendChild(panel);

    const state = {
      panel,
      dlBtn,
      dlText,
      hideTimer: null,
      isVideoHovered: false,
      isPanelHovered: false,
      visible: false,
      busy: false
    };

    videoStates.set(video, state);

    panel.addEventListener("mouseenter", () => {
      state.isPanelHovered = true;
      clearHideTimer(state);
    });

    panel.addEventListener("mouseleave", () => {
      state.isPanelHovered = false;
      scheduleHide(video, HIDE_DELAY_MS);
    });

    dlBtn.addEventListener("click", (e) => {
      e.preventDefault();
      e.stopPropagation();
      handleDownloadClick(video, state);
    });

    closeBtn.addEventListener("click", (e) => {
      e.preventDefault();
      e.stopPropagation();
      dismissedVideos.add(video);
      clearHideTimer(state);
      panel.remove();
      videoStates.delete(video);
    });

    return state;
  }

  // 7. Attach listeners to a <video> element
  function bindVideo(video) {
    if (boundVideos.has(video) || dismissedVideos.has(video)) return;
    boundVideos.add(video);

    video.addEventListener("mouseenter", () => {
      if (dismissedVideos.has(video)) return;
      showPanelForVideo(video);
      const state = videoStates.get(video);
      if (state) {
        state.isVideoHovered = true;
        clearHideTimer(state);
      }
    });

    video.addEventListener("mousemove", () => {
      if (dismissedVideos.has(video)) return;
      showPanelForVideo(video);
      const state = videoStates.get(video);
      if (state) {
        state.isVideoHovered = true;
        scheduleHide(video, HIDE_DELAY_MS);
      }
    });

    video.addEventListener("mouseleave", () => {
      const state = videoStates.get(video);
      if (state) {
        state.isVideoHovered = false;
        scheduleHide(video, HIDE_DELAY_MS);
      }
    });

    video.addEventListener("play", () => {
      if (dismissedVideos.has(video)) return;
      if (isVideoVisibleAndLarge(video)) {
        showPanelForVideo(video);
        scheduleHide(video, HIDE_DELAY_MS);
      }
    });
  }

  // 8. Scan DOM for <video> elements and clean up detached ones
  function scanVideos() {
    const videos = document.querySelectorAll("video");
    videos.forEach((video) => {
      if (!dismissedVideos.has(video)) {
        bindVideo(video);
      }
    });

    for (const [video, state] of videoStates.entries()) {
      if (!video.isConnected || dismissedVideos.has(video)) {
        clearHideTimer(state);
        if (state.panel) state.panel.remove();
        videoStates.delete(video);
      } else if (state.visible) {
        updatePanelPosition(video, state);
      }
    }
  }

  // 9. Coordinate-based hover check so custom player overlays don't block hover
  let rafPending = false;
  let lastMouseX = -1;
  let lastMouseY = -1;

  document.addEventListener(
    "mousemove",
    (e) => {
      lastMouseX = e.clientX;
      lastMouseY = e.clientY;
      if (rafPending) return;
      rafPending = true;

      requestAnimationFrame(() => {
        rafPending = false;
        const videos = document.querySelectorAll("video");
        videos.forEach((video) => {
          if (dismissedVideos.has(video)) return;
          if (!boundVideos.has(video)) bindVideo(video);
          if (!isVideoVisibleAndLarge(video)) return;

          const rect = video.getBoundingClientRect();
          const inside =
            lastMouseX >= rect.left &&
            lastMouseX <= rect.right &&
            lastMouseY >= rect.top &&
            lastMouseY <= rect.bottom;

          const state = videoStates.get(video);
          if (inside) {
            showPanelForVideo(video);
            const st = videoStates.get(video);
            if (st) {
              st.isVideoHovered = true;
              clearHideTimer(st);
            }
          } else if (state && state.isVideoHovered) {
            state.isVideoHovered = false;
            scheduleHide(video, HIDE_DELAY_MS);
          }
        });
      });
    },
    { passive: true }
  );

  // Update positions on scroll or resize
  const handleViewportChange = () => {
    for (const [video, state] of videoStates.entries()) {
      if (state.visible) {
        updatePanelPosition(video, state);
      }
    }
  };

  window.addEventListener("scroll", handleViewportChange, { capture: true, passive: true });
  window.addEventListener("resize", handleViewportChange, { passive: true });

  // Initial scan, MutationObserver, and periodic scan
  scanVideos();

  if (document.body) {
    let scanTimer = null;
    const observer = new MutationObserver(() => {
      if (scanTimer) return;
      scanTimer = setTimeout(() => {
        scanTimer = null;
        scanVideos();
      }, 250);
    });
    observer.observe(document.body, {
      childList: true,
      subtree: true
    });
  }

  setInterval(scanVideos, 1500);
})();
