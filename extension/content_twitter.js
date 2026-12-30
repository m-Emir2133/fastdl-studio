// FastDL Studio - Twitter / X Content Script
(function () {

  const ico = (d) => `<svg class="fvd-ico" viewBox="0 0 24 24" aria-hidden="true">${d}</svg>`;
  const I_CHECK = ico('<path d="M20 6 9 17l-5-5"/>');
  const I_ALERT = ico('<circle cx="12" cy="12" r="9"/><path d="M12 8v5M12 16.5v.01"/>');
  const I_INFO = ico('<circle cx="12" cy="12" r="9"/><path d="M12 11v5M12 7.5v.01"/>');
  const I_X = ico('<path d="M18 6 6 18M6 6l12 12"/>');
  const I_DL = ico('<path d="M12 4v11M7 11l5 5 5-5M5 20h14"/>');
  const I_CHEV = ico('<path d="m6 9 6 6 6-6"/>');
  const I_STAR = ico('<path d="m12 3 2.7 5.6 6.1.9-4.4 4.3 1 6.1L12 17l-5.4 2.9 1-6.1L3.2 9.5l6.1-.9z"/>');
  const I_MUSIC = ico('<path d="M9 18V6l10-2v12"/><circle cx="6.5" cy="18" r="2.5"/><circle cx="16.5" cy="16" r="2.5"/>');
  const I_OPEN = ico('<path d="M14 4h6v6M20 4 10 14M18 14v5a1 1 0 0 1-1 1H5a1 1 0 0 1-1-1V7a1 1 0 0 1 1-1h5"/>');

  // 1. Toast Notification Manager
  function showToast(title, message, type = "success") {
    let container = document.getElementById("fvd-twitter-toast-container");
    if (!container) {
      container = document.createElement("div");
      container.id = "fvd-twitter-toast-container";
      container.className = "fvd-twitter-toast-container";
      document.body.appendChild(container);
    }

    const toast = document.createElement("div");
    toast.className = `fvd-toast fvd-toast-${type}`;

    const iconMap = {
      success: I_CHECK,
      error: I_ALERT,
      warning: I_INFO
    };

    toast.innerHTML = `
      <div class="fvd-toast-icon">${iconMap[type] || I_INFO}</div>
      <div class="fvd-toast-body">
        <div class="fvd-toast-title"></div>
        <div class="fvd-toast-desc"></div>
      </div>
      <div class="fvd-toast-close">${I_X}</div>
    `;

    toast.querySelector(".fvd-toast-title").textContent = title;
    toast.querySelector(".fvd-toast-desc").textContent = message;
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
    }, 4500);
  }

  // 2. Trigger Download Helper (with fastdl:// auto-launch fallback)
  async function triggerDownload(url, quality = "En İyi Kalite (Oto MP4)", autoStart = true, openWindow = false) {
    const payload = {
      url: url || window.location.href,
      quality: quality,
      auto_start: autoStart,
      open_window: openWindow,
      source: "extension"
    };
    const resp = await fastdlBridge.send(payload, () =>
      showToast("FastDL Studio açılıyor...", "Uygulama açılınca video eklenecek.", "warning")
    );

    if (!resp.success) {
      showToast("İndirme eklenemedi", resp.error || "Bilinmeyen hata", "error");
    } else if (autoStart) {
      showToast("İndirme Başlatıldı!", `${quality} formatında arka planda indiriliyor...`, "success");
    } else {
      showToast("Sıraya eklendi", "Video uygulamada incelenmeye hazır.", "success");
    }
  }

  // 3. Extract Tweet URL
  function getTweetUrl(tweetEl) {
    if (!tweetEl) return window.location.href;

    const timeLink = tweetEl.querySelector('a[href*="/status/"] time')?.closest("a");
    const statusLink = timeLink || tweetEl.querySelector('a[href*="/status/"]');
    
    if (statusLink) {
      const href = statusLink.getAttribute("href") || "";
      let fullUrl = href.startsWith("http") ? href : `https://x.com${href}`;
      // Clean up params and subpaths like /photo/1 or /video/1
      fullUrl = fullUrl.split("?")[0].split("/photo/")[0].split("/video/")[0];
      return fullUrl;
    }

    if (window.location.href.includes("/status/")) {
      return window.location.href.split("?")[0].split("/photo/")[0].split("/video/")[0];
    }

    return window.location.href;
  }

  // 4. Inject Download Pill under Tweet Video (Bottom-Right)
  function injectPillUnderVideo(tweetEl) {
    const videoComp = tweetEl.querySelector('[data-testid="videoComponent"], [data-testid="videoPlayer"]');
    if (!videoComp) return;

    // Check if already injected
    if (tweetEl.querySelector(".fvd-twitter-pill-container")) return;

    const pillContainer = document.createElement("div");
    pillContainer.className = "fvd-twitter-pill-container";

    pillContainer.innerHTML = `
      <div class="fvd-twitter-pill-wrapper">
        <button class="fvd-twitter-pill" title="FastDL Studio ile Bu Videoyu İndir">
          <span class="fvd-twitter-pill-icon">${I_DL}</span>
          <span>Videoyu İndir</span>
          <span class="fvd-twitter-pill-arrow">${I_CHEV}</span>
        </button>
        <div class="fvd-twitter-dropdown">
          <button class="fvd-twitter-dropdown-item" data-quality="En İyi Kalite (Oto MP4)">
            <span class="fvd-twitter-item-icon">${I_STAR}</span>
            <div>
              <div class="fvd-twitter-item-title">En İyi Kalite (Oto MP4)</div>
              <div class="fvd-twitter-item-desc">Mevcut en yüksek çözünürlük</div>
            </div>
          </button>
          <div class="fvd-twitter-divider"></div>
          <button class="fvd-twitter-dropdown-item" data-quality="MP3 Ses (320 kbps)">
            <span class="fvd-twitter-item-icon">${I_MUSIC}</span>
            <div>
              <div class="fvd-twitter-item-title">MP3 Ses (320 kbps)</div>
              <div class="fvd-twitter-item-desc">Sadece ses olarak kaydet</div>
            </div>
          </button>
          <div class="fvd-twitter-divider"></div>
          <button class="fvd-twitter-dropdown-item" data-action="open">
            <span class="fvd-twitter-item-icon">${I_OPEN}</span>
            <div>
              <div class="fvd-twitter-item-title">Uygulamada Aç & İncele</div>
              <div class="fvd-twitter-item-desc">Masaüstü uygulamasında göster</div>
            </div>
          </button>
        </div>
      </div>
    `;

    const wrapper = pillContainer.querySelector(".fvd-twitter-pill-wrapper");
    const btn = pillContainer.querySelector(".fvd-twitter-pill");

    btn.addEventListener("click", (e) => {
      e.stopPropagation();
      wrapper.classList.toggle("open");
    });

    pillContainer.querySelectorAll(".fvd-twitter-dropdown-item").forEach((item) => {
      item.addEventListener("click", (e) => {
        e.stopPropagation();
        wrapper.classList.remove("open");

        const action = item.getAttribute("data-action");
        const quality = item.getAttribute("data-quality") || "En İyi Kalite (Oto MP4)";
        const tweetUrl = getTweetUrl(tweetEl);

        if (action === "open") {
          triggerDownload(tweetUrl, quality, false, true);
        } else {
          triggerDownload(tweetUrl, quality, true, false);
        }
      });
    });

    // Place right after the video component
    const videoParent = videoComp.parentElement;
    if (videoParent) {
      videoParent.appendChild(pillContainer);
    } else {
      videoComp.insertAdjacentElement("afterend", pillContainer);
    }
  }

  // 5. Inject Action Button into Tweet Bottom Bar (Next to Share/Bookmark)
  function injectActionButton(tweetEl) {
    const actionGroup = tweetEl.querySelector('[role="group"]');
    if (!actionGroup) return;

    if (actionGroup.querySelector(".fvd-twitter-action")) return;

    const actionDiv = document.createElement("div");
    actionDiv.className = "fvd-twitter-action";
    actionDiv.setAttribute("role", "button");
    actionDiv.setAttribute("tabindex", "0");
    actionDiv.title = "Videoyu İndir (FastDL Studio)";

    actionDiv.innerHTML = `
      <div class="fvd-twitter-btn-inner">
        <svg viewBox="0 0 24 24" class="fvd-twitter-icon" aria-hidden="true">
          <path d="M12 2.5a.75.75 0 0 1 .75.75v10.19l3.72-3.72a.75.75 0 1 1 1.06 1.06l-5 5a.75.75 0 0 1-1.06 0l-5-5a.75.75 0 1 1 1.06-1.06l3.72 3.72V3.25A.75.75 0 0 1 12 2.5zm-8 14a.75.75 0 0 1 .75.75v2.5c0 .414.336.75.75.75h13c.414 0 .75-.336.75-.75v-2.5a.75.75 0 0 1 1.5 0v2.5A2.25 2.25 0 0 1 18.5 22h-13A2.25 2.25 0 0 1 3 19.75v-2.5a.75.75 0 0 1 .75-.75z"/>
        </svg>
      </div>
    `;

    actionDiv.addEventListener("click", (e) => {
      e.stopPropagation();
      e.preventDefault();
      const tweetUrl = getTweetUrl(tweetEl);
      triggerDownload(tweetUrl, "En İyi Kalite (Oto MP4)", true, false);
    });

    actionGroup.appendChild(actionDiv);
  }

  // 6. Process all tweets on the page
  function processTweets() {
    const tweets = document.querySelectorAll('article[data-testid="tweet"]');
    tweets.forEach((tweet) => {
      // Check if tweet contains a video or GIF
      const hasVideo = tweet.querySelector('video, [data-testid="videoComponent"], [data-testid="videoPlayer"], [data-testid="playButton"]');
      if (hasVideo) {
        injectPillUnderVideo(tweet);
        injectActionButton(tweet);
      }
    });

    // Also process standalone modal/video player viewer if opened
    const modal = document.querySelector('div[aria-modal="true"], div[role="dialog"]');
    if (modal) {
      const modalVideo = modal.querySelector('video');
      if (modalVideo && !modal.querySelector(".fvd-twitter-pill-container")) {
        const pillContainer = document.createElement("div");
        pillContainer.className = "fvd-twitter-pill-container";
        pillContainer.style.position = "fixed";
        pillContainer.style.bottom = "64px";
        pillContainer.style.right = "24px";
        pillContainer.style.zIndex = "2147483647";

        pillContainer.innerHTML = `
          <div class="fvd-twitter-pill-wrapper">
            <button class="fvd-twitter-pill" style="padding: 8px 16px; font-size: 13px;">
              <span class="fvd-twitter-pill-icon">${I_DL}</span>
              <span>Videoyu İndir</span>
              <span class="fvd-twitter-pill-arrow">${I_CHEV}</span>
            </button>
            <div class="fvd-twitter-dropdown" style="top: auto; bottom: calc(100% + 6px);">
              <button class="fvd-twitter-dropdown-item" data-quality="En İyi Kalite (Oto MP4)">
                <span class="fvd-twitter-item-icon">${I_STAR}</span>
                <div>
                  <div class="fvd-twitter-item-title">En İyi Kalite (Oto MP4)</div>
                  <div class="fvd-twitter-item-desc">Mevcut en yüksek çözünürlük</div>
                </div>
              </button>
              <div class="fvd-twitter-divider"></div>
              <button class="fvd-twitter-dropdown-item" data-quality="MP3 Ses (320 kbps)">
                <span class="fvd-twitter-item-icon">${I_MUSIC}</span>
                <div>
                  <div class="fvd-twitter-item-title">MP3 Ses (320 kbps)</div>
                  <div class="fvd-twitter-item-desc">Sadece ses olarak kaydet</div>
                </div>
              </button>
            </div>
          </div>
        `;

        const wrapper = pillContainer.querySelector(".fvd-twitter-pill-wrapper");
        const btn = pillContainer.querySelector(".fvd-twitter-pill");
        btn.addEventListener("click", (e) => {
          e.stopPropagation();
          wrapper.classList.toggle("open");
        });

        pillContainer.querySelectorAll(".fvd-twitter-dropdown-item").forEach((item) => {
          item.addEventListener("click", (e) => {
            e.stopPropagation();
            wrapper.classList.remove("open");
            const quality = item.getAttribute("data-quality") || "En İyi Kalite (Oto MP4)";
            triggerDownload(window.location.href, quality, true);
          });
        });

        modal.appendChild(pillContainer);
      }
    }
  }

  // Close dropdown on outside click
  document.addEventListener("click", (e) => {
    const openWrappers = document.querySelectorAll(".fvd-twitter-pill-wrapper.open");
    openWrappers.forEach((w) => {
      if (!w.contains(e.target)) {
        w.classList.remove("open");
      }
    });
  });

  // 7. Dynamic Observer for Infinite Scrolling Feed
  processTweets();

  let scanTimer = null;
  const observer = new MutationObserver(() => {
    if (scanTimer) clearTimeout(scanTimer);
    scanTimer = setTimeout(processTweets, 250);
  });

  observer.observe(document.body, {
    childList: true,
    subtree: true
  });
})();
