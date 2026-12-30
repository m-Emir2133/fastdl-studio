// Fast Video Downloader - Pornhub Main World Hook
// Runs in MAIN world with direct access to page memory (window.flashvars, window.playerObjList, qualityItems)
(function () {
  let lastReportedHash = "";

  function harvestPageStreams() {
    try {
      const items = [];

      function extractDefsFromObj(obj) {
        if (!obj) return [];
        let defs = obj.mediaDefinitions;
        if (typeof defs === "string") {
          try { defs = JSON.parse(defs); } catch (e) { defs = []; }
        }
        return Array.isArray(defs) ? defs : [];
      }

      // 1. Check window.flashvars_*
      for (const key in window) {
        if (key.indexOf("flashvars_") === 0 && window[key]) {
          const fv = window[key];
          if (fv.is_preroll || fv.type === "preroll" || fv.is_ad) continue;
          const duration = parseInt(fv.video_duration || 0, 10);
          if (duration > 0 && duration < 45) continue;

          const defs = extractDefsFromObj(fv);
          if (defs.length > 0) {
            const meta = { duration: duration, title: fv.video_title || "" };
            defs.forEach(m => {
              if (m) {
                m._meta = meta;
                items.push(m);
              }
            });
          }
        }
        // 2. Check window.qualityItems_*
        if (key.indexOf("qualityItems_") === 0 && Array.isArray(window[key])) {
          for (const q of window[key]) {
            if (q && (q.url || q.videoUrl)) {
              items.push({
                videoUrl: q.url || q.videoUrl,
                quality: q.quality || q.text,
                format: "mp4"
              });
            }
          }
        }
      }

      // 3. Check window.playerObjList
      if (window.playerObjList) {
        for (const pid in window.playerObjList) {
          const p = window.playerObjList[pid];
          if (!p) continue;
          if (p.is_preroll || p.type === "preroll" || p.is_ad) continue;
          const duration = parseInt(p.video_duration || 0, 10);
          if (duration > 0 && duration < 45) continue;

          const defs = extractDefsFromObj(p);
          if (defs.length > 0) {
            const meta = { duration: duration, title: p.video_title || "" };
            defs.forEach(m => {
              if (m) {
                m._meta = meta;
                items.push(m);
              }
            });
          }
        }
      }

      // Filter valid video URLs
      const valid = items.filter(
        (i) => i && i.videoUrl && typeof i.videoUrl === "string" && i.videoUrl.indexOf("http") === 0
      );

      if (valid.length > 0) {
        const hash = valid.map((v) => v.videoUrl).join("|");
        if (hash !== lastReportedHash) {
          lastReportedHash = hash;
          const jsonStr = JSON.stringify(valid);
          document.dispatchEvent(
            new CustomEvent("FVD_PH_STREAMS_READY", {
              detail: jsonStr
            })
          );
          window.postMessage({ type: "FVD_PH_STREAMS_READY", payload: jsonStr }, "*");
        }
      }
    } catch (e) {}
  }

  // Initial harvest
  harvestPageStreams();

  // Periodic harvest for dynamic/late player initialization
  const interval = setInterval(harvestPageStreams, 800);
  setTimeout(() => clearInterval(interval), 30000);

  document.addEventListener("DOMContentLoaded", harvestPageStreams);
  window.addEventListener("load", harvestPageStreams);

  // Also listen for manual probe request from isolated content script
  document.addEventListener("FVD_PH_REQUEST_PROBE", harvestPageStreams);
})();
