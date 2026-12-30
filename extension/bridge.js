// FastDL Studio - İçerik betikleri için ortak köprü
// Sayfalar 127.0.0.1'e doğrudan istek atamaz (Chrome yerel ağ koruması engeller);
// tüm istekler arka plan servisi üzerinden gider.
(function () {
  if (globalThis.fastdlBridge) return;

  const WAKE_WAIT_MS = 25000;

  function launchDesktop() {
    if (!document.body) return;
    let frame = document.getElementById("fvd-launcher-frame");
    if (!frame) {
      frame = document.createElement("iframe");
      frame.id = "fvd-launcher-frame";
      frame.style.display = "none";
      document.body.appendChild(frame);
    }
    frame.src = "fastdl://start";
  }

  async function ask(message) {
    try {
      const resp = await chrome.runtime.sendMessage(message);
      return resp || { success: false, error: "Eklenti yanıt vermedi." };
    } catch (e) {
      // Eklenti güncellendiğinde açık sekmelerdeki eski betiğin bağlantısı kopar
      return { success: false, error: "Eklenti yenilendi. Sayfayı yenileyip tekrar deneyin." };
    }
  }

  // İndirmeyi uygulamaya iletir. Uygulama kapalıysa başlatır, açılınca aynı isteği gönderir.
  async function send(payload, onWaking) {
    const first = await ask({ action: "ADD_TO_IDM", payload });
    if (first.success || !first.offline) return first;

    launchDesktop();
    if (onWaking) onWaking();
    const second = await ask({ action: "ADD_TO_IDM", payload, waitMs: WAKE_WAIT_MS });
    if (!second.success && second.offline) {
      second.error = "FastDL Studio açılamadı. Uygulamayı elle başlatıp tekrar deneyin.";
    }
    return second;
  }

  globalThis.fastdlBridge = { send };
})();
