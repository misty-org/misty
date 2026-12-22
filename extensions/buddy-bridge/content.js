// Tier 2 scroll-locked DOM anchor tracker for Misty Buddy Bridge.
// Reports bounding rects strictly to the authenticated local background worker.
(() => {
  let trackedSelector = null;
  let scheduled = false;

  function reportHeartbeat() {
    chrome.runtime.sendMessage({
      type: "heartbeat",
      url: location.href,
      title: document.title,
    });
  }

  function reportTracked() {
    scheduled = false;
    if (!trackedSelector) return;
    const el = document.querySelector(trackedSelector);
    if (!el) return;
    const r = el.getBoundingClientRect();
    chrome.runtime.sendMessage({
      type: "anchor_update",
      payload: {
        selector: trackedSelector,
        x: r.left,
        y: r.top,
        width: r.width,
        height: r.height,
        viewportWidth: window.innerWidth,
        viewportHeight: window.innerHeight,
      },
    });
  }

  function scheduleReport() {
    if (!trackedSelector || scheduled) return;
    scheduled = true;
    requestAnimationFrame(reportTracked);
  }

  window.addEventListener("scroll", scheduleReport, { passive: true, capture: true });
  window.addEventListener("resize", scheduleReport, { passive: true });
  document.addEventListener("visibilitychange", () => {
    if (!document.hidden) reportHeartbeat();
  });

  chrome.runtime.onMessage.addListener((msg) => {
    if (msg?.type === "track_selector" && typeof msg.selector === "string") {
      trackedSelector = msg.selector;
      scheduleReport();
    }
  });

  reportHeartbeat();
})();
