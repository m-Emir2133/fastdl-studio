// FastDL Studio - YouTube Content Script
(function () {

  const ico = (d) => `<svg class="fvd-ico" viewBox="0 0 24 24" aria-hidden="true">${d}</svg>`;
  const I_CHECK = ico('<path d="M20 6 9 17l-5-5"/>');
  const I_ALERT = ico('<circle cx="12" cy="12" r="9"/><path d="M12 8v5M12 16.5v.01"/>');
  const I_INFO = ico('<circle cx="12" cy="12" r="9"/><path d="M12 11v5M12 7.5v.01"/>');
  const I_X = ico('<path d="M18 6 6 18M6 6l12 12"/>');
  const I_DL = ico('<path d="M12 4v11M7 11l5 5 5-5M5 20h14"/>');
  const I_CHEV = ico('<path d="m6 9 6 6 6-6"/>');
  const I_STAR = ico('<path d="m12 3 2.7 5.6 6.1.9-4.4 4.3 1 6.1L12 17l-5.4 2.9 1-6.1L3.2 9.5l6.1-.9z"/>');
  const I_FILM = ico('<rect x="3" y="5" width="18" height="14" rx="2"/><path d="M3 9h18M3 15h18M8 5v14M16 5v14"/>');
  const I_MUSIC = ico('<path d="M9 18V6l10-2v12"/><circle cx="6.5" cy="18" r="2.5"/><circle cx="16.5" cy="16" r="2.5"/>');
  const I_OPEN = ico('<path d="M14 4h6v6M20 4 10 14M18 14v5a1 1 0 0 1-1 1H5a1 1 0 0 1-1-1V7a1 1 0 0 1 1-1h5"/>');

  // 1. Toast Notification Manager
  function showToast(title, message, type = "success") {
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

  // 2. Send Download Request to Local Desktop App (or auto-launch via fastdl://)
  async function triggerDownload(url, quality, autoStart = true, openWindow = false) {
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
      showToast("İndirme Başlatıldı!", `${quality} kalitesinde arka planda indiriliyor...`, "success");
    } else {
      showToast("Sıraya eklendi", "Video uygulamada incelenmeye hazır.", "success");
    }
  }

  // 3. Create Button directly under the video player on the right edge
  function injectCornerButton() {
    const isWatch = /^\/(watch|live\/)/.test(window.location.pathname);
    const isShorts = window.location.pathname.startsWith("/shorts");
    if (!isWatch && !isShorts) return;

    // Videonun ÜSTÜNDE kalan eski butonu temizle (kullanıcı videonun üstünde istemiyor)
    const oldOnPlayer = document.querySelector("#movie_player #fvd-corner-container, .html5-video-player #fvd-corner-container");
    if (oldOnPlayer) {
      oldOnPlayer.remove();
    }

    // Shorts için sağ sütundaki buton çubuğuna ekle
    if (isShorts) {
      // Birden çok Shorts aynı anda yüklü olabilir; ekranda görünenin düğme çubuğunu seç
      const shortsActions = [
        ...document.querySelectorAll(
          "reel-action-bar-view-model, ytd-reel-video-renderer[is-active] #actions, ytd-shorts #actions"
        )
      ].find((el) => {
        const r = el.getBoundingClientRect();
        const mid = r.top + r.height / 2;
        return r.height > 0 && mid > 0 && mid < window.innerHeight;
      });
      const oldBtn = document.getElementById("fvd-shorts-btn");
      if (shortsActions && !shortsActions.contains(oldBtn)) {
        // Kaydırınca aktif Shorts değişir; düğme önceki videoda kalmasın
        if (oldBtn) oldBtn.remove();
        const sBtn = document.createElement("button");
        sBtn.id = "fvd-shorts-btn";
        sBtn.className = "fvd-action-btn";
        sBtn.style.margin = "8px 0";
        sBtn.innerHTML = `<span style="display:inline-flex">${I_DL}</span><span>İndir</span>`;
        sBtn.title = "Bu Shorts Videosunu İndir";
        sBtn.addEventListener("click", () => {
          triggerDownload(window.location.href, "En İyi Kalite (Oto MP4)", true);
        });
        shortsActions.prepend(sBtn);
      }
      return;
    }

    // Hedef: Videonun HEMEN ALTINDA, sağ alt köşeye hizalı
    const below = document.querySelector("#below");
    const metadata = document.querySelector("ytd-watch-metadata");
    // Sayfa iskeleti yüklenirken #below henüz yoktur; gözlemci hazır olunca tekrar dener
    if (!below) return;

    const existing = document.getElementById("fvd-corner-container");
    if (below.contains(existing)) return;
    if (existing) existing.remove();

    const beforeSibling = metadata && metadata.parentNode === below ? metadata : below.firstChild;

    const container = document.createElement("div");
    container.id = "fvd-corner-container";
    container.className = "fvd-corner-container";

    container.innerHTML = `
      <div class="fvd-btn-wrapper">
        <button class="fvd-corner-btn" title="FastDL Studio ile Bu Videoyu İndir">
          <span class="fvd-btn-icon">${I_DL}</span>
          <span class="fvd-btn-text">Videoyu İndir</span>
          <span class="fvd-btn-arrow">${I_CHEV}</span>
        </button>
        <div class="fvd-dropdown">
          <div class="fvd-dropdown-header">İndirme Seçenekleri</div>
          
          <button class="fvd-dropdown-item" data-quality="En İyi Kalite (Oto MP4)">
            <span class="fvd-item-icon">${I_STAR}</span>
            <div class="fvd-item-info">
              <span class="fvd-item-title">En İyi Kalite (Oto MP4)</span>
              <span class="fvd-item-desc">Mevcut en yüksek çözünürlük + ses</span>
            </div>
          </button>

          <button class="fvd-dropdown-item" data-quality="Full HD (1080p)">
            <span class="fvd-item-icon">${I_FILM}</span>
            <div class="fvd-item-info">
              <span class="fvd-item-title">Full HD (1080p)</span>
              <span class="fvd-item-desc">1080p net video kalitesi</span>
            </div>
          </button>

          <button class="fvd-dropdown-item" data-quality="4K Ultra HD (2160p)">
            <span class="fvd-item-icon">${I_FILM}</span>
            <div class="fvd-item-info">
              <span class="fvd-item-title">4K Ultra HD (2160p)</span>
              <span class="fvd-item-desc">Ultra yüksek 4K çözünürlük</span>
            </div>
          </button>

          <div class="fvd-dropdown-divider"></div>

          <button class="fvd-dropdown-item" data-quality="MP3 Ses (320 kbps)">
            <span class="fvd-item-icon">${I_MUSIC}</span>
            <div class="fvd-item-info">
              <span class="fvd-item-title">MP3 Ses (320 kbps)</span>
              <span class="fvd-item-desc">Sadece ses, stüdyo kalitesi</span>
            </div>
          </button>

          <div class="fvd-dropdown-divider"></div>

          <button class="fvd-dropdown-item" data-action="open">
            <span class="fvd-item-icon">${I_OPEN}</span>
            <div class="fvd-item-info">
              <span class="fvd-item-title">Uygulamada Aç & İncele</span>
              <span class="fvd-item-desc">Tüm formatları masaüstünde gör</span>
            </div>
          </button>
        </div>
      </div>
    `;

    // Dropdown toggle
    const wrapper = container.querySelector(".fvd-btn-wrapper");
    const btn = container.querySelector(".fvd-corner-btn");
    btn.addEventListener("click", (e) => {
      e.stopPropagation();
      wrapper.classList.toggle("open");
    });

    // Option clicks
    container.querySelectorAll(".fvd-dropdown-item").forEach((item) => {
      item.addEventListener("click", (e) => {
        e.stopPropagation();
        wrapper.classList.remove("open");

        const action = item.getAttribute("data-action");
        const quality = item.getAttribute("data-quality") || "En İyi Kalite (Oto MP4)";
        const currentUrl = window.location.href;

        if (action === "open") {
          triggerDownload(currentUrl, quality, false, true);
        } else {
          triggerDownload(currentUrl, quality, true, false);
        }
      });
    });

    below.insertBefore(container, beforeSibling);
  }

  // 4. Also Inject Button to YouTube Action Bar (Next to Like/Share)
  function injectActionBarButton() {
    if (!/^\/(watch|live\/)/.test(window.location.pathname)) return;
    if (document.getElementById("fvd-action-bar-btn")) return;

    const actionContainer = document.querySelector(
      "#actions #top-level-buttons-computed, #actions-inner #top-level-buttons-computed, ytd-menu-renderer[menu-active] #top-level-buttons-computed"
    );

    if (!actionContainer) return;

    const btn = document.createElement("button");
    btn.id = "fvd-action-bar-btn";
    btn.className = "fvd-action-btn";
    btn.innerHTML = `<span style="display:inline-flex">${I_DL}</span><span>İndir</span>`;
    btn.title = "FastDL Studio ile Hızlı İndir";

    btn.addEventListener("click", () => {
      triggerDownload(window.location.href, "En İyi Kalite (Oto MP4)", true, false);
    });

    actionContainer.prepend(btn);
  }

  // Close dropdown on outside click
  document.addEventListener("click", (e) => {
    const openWrapper = document.querySelector(".fvd-btn-wrapper.open");
    if (openWrapper && !openWrapper.contains(e.target)) {
      openWrapper.classList.remove("open");
    }
  });

  // 5. Watch for Navigation & SPA DOM Changes
  function checkAndInject() {
    injectCornerButton();
    injectActionBarButton();
  }

  // Initial check
  checkAndInject();

  // YouTube SPA events
  window.addEventListener("yt-navigate-finish", checkAndInject);
  window.addEventListener("yt-page-data-updated", checkAndInject);
  window.addEventListener("popstate", checkAndInject);

  // Fallback observer
  let injectTimer = null;
  const observer = new MutationObserver(() => {
    if (injectTimer) return;
    injectTimer = setTimeout(() => {
      injectTimer = null;
      checkAndInject();
    }, 300);
  });

  observer.observe(document.body, {
    childList: true,
    subtree: true
  });
})();
