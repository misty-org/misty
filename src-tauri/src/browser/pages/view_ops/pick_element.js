// Adapted from Orca grab-guest-overlay-script and grab-guest-element-context-script.
// MIT, Copyright (c) 2026 Lovecast Inc. Only used in a fresh isolated WKContentWorld.
async function pickElement(action, token) {
  const previous = globalThis.mistyPick;
  if (action === "cancel") {
    if (previous?.token === token) previous.stop();
    return null;
  }
  if (action === "verify") {
    return previous?.token === token ? previous.current() : null;
  }
  previous?.stop();
  if (document.hidden || !document.body || window.top !== window) return null;
  const original = location.href;
  const position = (element) => {
    if (
      !element?.isConnected ||
      element.ownerDocument !== document ||
      original !== location.href ||
      document.hidden ||
      element.isContentEditable ||
      element.closest(
        "input, textarea, select, option, [contenteditable], iframe, frame, object, embed",
      )
    )
      return null;
    const result = [];
    while (element !== document.body) {
      if (!element?.parentElement || result.length === 32) return null;
      let index = 1;
      for (
        let sibling = element.previousElementSibling;
        sibling;
        sibling = sibling.previousElementSibling
      ) {
        if (++index > 4096) return null;
      }
      result.unshift(index);
      element = element.parentElement;
    }
    return result.length ? JSON.stringify(result) : null;
  };
  return new Promise((resolve) => {
    const overlay = document.createElement("div");
    const ring = document.createElement("div");
    overlay.setAttribute("popover", "manual");
    if (!overlay.showPopover) {
      resolve(null);
      return;
    }
    overlay.style.cssText =
      "all:initial!important;position:fixed!important;inset:0!important;display:block!important;border:0!important;background:transparent!important;pointer-events:auto!important;cursor:crosshair!important";
    ring.style.cssText =
      "all:initial!important;position:fixed!important;pointer-events:none!important;outline:2px solid Highlight!important";
    overlay.append(ring);
    document.documentElement.append(overlay);
    try {
      overlay.showPopover();
    } catch {
      overlay.remove();
      resolve(null);
      return;
    }
    const target = (event) =>
      document
        .elementsFromPoint(event.clientX, event.clientY)
        .find((node) => !overlay.contains(node));
    const events = [
      "pointerdown",
      "mousedown",
      "pointerup",
      "mouseup",
      "dblclick",
      "auxclick",
      "click",
      "contextmenu",
    ];
    let element = null;
    let path = null;
    let timer;
    const state = {
      token,
      stop() {
        clearTimeout(timer);
        window.removeEventListener("pagehide", state.stop, true);
        document.removeEventListener("visibilitychange", state.stop, true);
        if (globalThis.mistyPick === state) delete globalThis.mistyPick;
        finish(null);
      },
      current() {
        return path && position(element) === path ? path : null;
      },
    };
    function finish(value) {
      for (const name of events) window.removeEventListener(name, press, true);
      window.removeEventListener("pointermove", move, true);
      window.removeEventListener("keydown", key, true);
      overlay.remove();
      resolve(value);
    }
    function key(event) {
      if (!event.isTrusted || event.key !== "Escape") return;
      event.preventDefault();
      event.stopImmediatePropagation();
      state.stop();
    }
    function move(event) {
      if (!event.isTrusted) return;
      const node = target(event);
      const box = position(node) && node.getBoundingClientRect();
      for (const key of ["left", "top", "width", "height"]) {
        ring.style.setProperty(key, (box?.[key] ?? 0) + "px", "important");
      }
    }
    function press(event) {
      if (!event.isTrusted || (event.type === "click" && event.detail === 0)) return;
      if (!overlay.isConnected || !overlay.contains(event.target)) {
        state.stop();
        return;
      }
      event.preventDefault();
      event.stopImmediatePropagation();
      if (event.type === "contextmenu") {
        state.stop();
        return;
      }
      if (event.type !== "click" || event.button !== 0) return;
      element = target(event);
      path = position(element);
      if (!path) {
        state.stop();
        return;
      }
      clearTimeout(timer);
      timer = setTimeout(state.stop, 120000);
      finish(path);
    }
    globalThis.mistyPick = state;
    timer = setTimeout(state.stop, 8500);
    window.addEventListener("pagehide", state.stop, true);
    document.addEventListener("visibilitychange", state.stop, true);
    window.addEventListener("keydown", key, true);
    window.addEventListener("pointermove", move, true);
    for (const name of events) window.addEventListener(name, press, true);
  });
}
