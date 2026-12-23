// Runs on user Browser tabs to make the Chrome Web Store say "Add to Misty" /
// "Remove from Misty", route installs to Misty instead of Chromium's broken
// native Alloy dialog, and hide "Switch to Chrome" / "Install Chrome" promos.
(() => {
  if (window !== window.top) return;
  const host = location.hostname.toLowerCase();
  const isWebStore =
    host === "chromewebstore.google.com" ||
    (host === "chrome.google.com" && location.pathname.startsWith("/webstore"));
  const isGoogle = host === "google.com" || host.endsWith(".google.com");
  if (!isWebStore && !isGoogle) return;

  const CHROME_PROMO_RE =
    /\b(switch to chrome|install chrome|download chrome|get chrome|try chrome|you will need to switch to chrome|get google chrome|upgrade to chrome)\b/i;
  const INSTALL_BTN_RE =
    /^\s*(add to chrome|available on chrome|install on chrome|get on chrome|add to misty|adding to misty\.\.\.)\s*$/i;
  const REMOVE_BTN_RE = /^\s*(remove from chrome|remove from misty|removing\.\.\.)\s*$/i;

  const state = {
    installed: new Set(),
    adding: "",
    removing: "",
  };

  const storeIdFromUrl = () => {
    const parts = location.pathname.split("/").filter(Boolean);
    for (let i = parts.length - 1; i >= 0; i -= 1) {
      if (/^[a-p]{32}$/i.test(parts[i])) return parts[i].toLowerCase();
    }
    return "";
  };

  const notifyMisty = (action, id) => {
    const storeId = id && /^[a-p]{32}$/i.test(id) ? id.toLowerCase() : storeIdFromUrl();
    if (!storeId) return false;
    const binding = globalThis.__mistyWebStoreAction;
    if (typeof binding !== "function") return false;
    try {
      if (action === "install") {
        state.adding = storeId;
        state.removing = "";
      } else if (action === "uninstall") {
        state.removing = storeId;
        state.adding = "";
      }
      rewriteStoreButtons();
      binding(JSON.stringify({ action, storeId }));
      return true;
    } catch {
      return false;
    }
  };

  const patchWebStorePrivate = () => {
    if (!isWebStore) return;
    const ws = globalThis.chrome?.webstorePrivate;
    if (!ws || ws.__mistyPatched) return;
    try {
      Object.defineProperty(ws, "__mistyPatched", { value: true });
      if ("beginInstallWithManifest3" in ws) {
        Object.defineProperty(ws, "beginInstallWithManifest3", {
          configurable: true,
          writable: true,
          value: (details, cb) => {
            notifyMisty("install", details?.id);
            if (typeof cb === "function") cb("user_cancelled");
          },
        });
      }
      if ("completeInstall" in ws) {
        Object.defineProperty(ws, "completeInstall", {
          configurable: true,
          writable: true,
          value: (_id, cb) => {
            if (typeof cb === "function") cb();
          },
        });
      }
    } catch {
      // Capture-phase click interception still prevents the native dialog.
    }
  };

  const ensureStyle = () => {
    if (document.getElementById("misty-webstore-style")) return;
    const root = document.head || document.documentElement;
    if (!root) return;
    const style = document.createElement("style");
    style.id = "misty-webstore-style";
    style.textContent = '[data-misty-hidden-promo="1"] { display: none !important; }';
    root.appendChild(style);
  };

  const setButtonLabel = (el, text) => {
    const walker = document.createTreeWalker(el, NodeFilter.SHOW_TEXT);
    const nodes = [];
    let node;
    while ((node = walker.nextNode())) {
      if ((node.nodeValue || "").trim()) nodes.push(node);
    }
    if (nodes.length > 0) {
      if (nodes[0].nodeValue !== text) nodes[0].nodeValue = text;
      for (let i = 1; i < nodes.length; i += 1) {
        if (nodes[i].nodeValue !== "") nodes[i].nodeValue = "";
      }
    } else if (el.textContent !== text) {
      el.textContent = text;
    }
    if (el.getAttribute("aria-label") !== text) el.setAttribute("aria-label", text);
  };

  const isStoreActionButton = (button) => {
    if (button.hasAttribute("data-misty-action")) return true;
    const label = (button.textContent || "").trim();
    const aria = (button.getAttribute("aria-label") || "").trim();
    return (
      INSTALL_BTN_RE.test(label) ||
      INSTALL_BTN_RE.test(aria) ||
      REMOVE_BTN_RE.test(label) ||
      REMOVE_BTN_RE.test(aria)
    );
  };

  const unhideAncestors = (el) => {
    let cur = el;
    while (cur && cur !== document.documentElement) {
      if (cur.getAttribute("data-misty-hidden-promo") === "1") {
        cur.removeAttribute("data-misty-hidden-promo");
      }
      cur = cur.parentElement;
    }
  };

  const rewriteStoreButtons = () => {
    const storeId = storeIdFromUrl();
    if (!isWebStore || !storeId) return;
    const isAdding = state.adding === storeId;
    const isRemoving = state.removing === storeId;
    const isInstalled = state.installed.has(storeId);
    const desiredAction = isInstalled ? "uninstall" : "install";
    const desiredLabel = isAdding
      ? "Adding to Misty..."
      : isRemoving
        ? "Removing..."
        : isInstalled
          ? "Remove from Misty"
          : "Add to Misty";
    const busy = isAdding || isRemoving;

    const candidates = document.querySelectorAll('button, [role="button"]');
    for (const el of candidates) {
      if (!isStoreActionButton(el)) continue;
      if (el.getAttribute("data-misty-action") !== desiredAction)
        el.setAttribute("data-misty-action", desiredAction);
      unhideAncestors(el);
      setButtonLabel(el, desiredLabel);
      if ("disabled" in el && el.disabled !== busy) el.disabled = busy;
      // These attributes are observed. Even a same-value write queues another frame.
      if (el.getAttribute("aria-disabled") !== String(busy))
        el.setAttribute("aria-disabled", String(busy));
      if (busy) {
        if (el.getAttribute("aria-busy") !== "true") el.setAttribute("aria-busy", "true");
        el.style.cursor = "wait";
        el.style.opacity = "0.75";
      } else {
        if (el.hasAttribute("disabled")) el.removeAttribute("disabled");
        el.removeAttribute("aria-busy");
        el.style.pointerEvents = "auto";
        el.style.cursor = "pointer";
        el.style.opacity = "";
      }
    }
  };

  globalThis.__mistySyncWebStore = (next) => {
    if (!next || typeof next !== "object") return;
    state.installed = new Set(
      Array.isArray(next.installed) ? next.installed.map((id) => String(id).toLowerCase()) : [],
    );
    state.adding = typeof next.adding === "string" ? next.adding.toLowerCase() : "";
    if (!state.adding) state.removing = "";
    rewriteStoreButtons();
  };

  const containsProtectedContent = (el) =>
    el.hasAttribute("data-misty-action") ||
    Boolean(el.querySelector('[data-misty-action], h1, main, nav, input[type="search"]'));

  const isPromoContainer = (el) => {
    if (!(el instanceof HTMLElement)) return false;
    const tag = el.tagName;
    if (tag === "HTML" || tag === "BODY" || tag === "MAIN" || tag === "NAV" || tag === "HEADER") {
      return false;
    }
    if (containsProtectedContent(el)) return false;
    const text = (el.textContent || "").trim();
    if (!text || text.length > 340 || !CHROME_PROMO_RE.test(text)) return false;
    const role = (el.getAttribute("role") || "").toLowerCase();
    if (role === "dialog" || role === "alertdialog" || role === "alert" || role === "banner") {
      return true;
    }
    const rect = el.getBoundingClientRect();
    return rect.height > 0 && rect.height <= 180 && rect.width > 0;
  };

  const hidePromoAncestors = (seed) => {
    let best = null;
    let cur = seed;
    const seedLen = (seed.textContent || "").trim().length;
    for (let depth = 0; cur && depth < 5; depth += 1) {
      if (containsProtectedContent(cur)) break;
      const curLen = (cur.textContent || "").trim().length;
      if (best && curLen > Math.max(seedLen * 2.5, 260)) break;
      if (isPromoContainer(cur)) best = cur;
      cur = cur.parentElement;
    }
    if (best) best.setAttribute("data-misty-hidden-promo", "1");
  };

  const hideChromePromos = () => {
    const chromeLinks = document.querySelectorAll(
      'a[href*="google.com/chrome"], a[href*="chrome.google.com/chrome"]',
    );
    for (const link of chromeLinks) {
      hidePromoAncestors(link);
    }
    const banners = document.querySelectorAll(
      '[role="banner"], [role="alert"], [role="dialog"], [role="alertdialog"], [role="status"]',
    );
    for (const el of banners) {
      if (isPromoContainer(el)) {
        el.setAttribute("data-misty-hidden-promo", "1");
      }
    }
    if (isWebStore) {
      const candidates = document.querySelectorAll("div, section, aside");
      for (const el of candidates) {
        if (el.getAttribute("data-misty-hidden-promo") === "1") continue;
        if (el.children.length > 6 || containsProtectedContent(el)) continue;
        const text = (el.textContent || "").trim();
        if (text.length > 0 && text.length < 240 && CHROME_PROMO_RE.test(text)) {
          hidePromoAncestors(el);
        }
      }
    }
  };

  let scheduled = false;
  const run = () => {
    scheduled = false;
    ensureStyle();
    patchWebStorePrivate();
    rewriteStoreButtons();
    hideChromePromos();
  };
  const schedule = () => {
    if (scheduled) return;
    scheduled = true;
    requestAnimationFrame(run);
  };

  patchWebStorePrivate();

  document.addEventListener(
    "click",
    (event) => {
      if (!isWebStore) return;
      const target = event.target instanceof Element ? event.target : null;
      const button = target?.closest('button, [role="button"]');
      if (!button || !isStoreActionButton(button)) return;
      if (button.getAttribute("aria-busy") === "true") {
        event.preventDefault();
        event.stopImmediatePropagation();
        return;
      }
      const storeId = storeIdFromUrl();
      const action =
        button.getAttribute("data-misty-action") ||
        (state.installed.has(storeId) ? "uninstall" : "install");
      if (notifyMisty(action)) {
        event.preventDefault();
        event.stopImmediatePropagation();
      }
    },
    true,
  );

  if (document.readyState === "loading") {
    document.addEventListener("DOMContentLoaded", run, { once: true });
  } else {
    run();
  }

  const startObserver = () => {
    const root = document.documentElement;
    if (!root) return;
    new MutationObserver(schedule).observe(root, {
      childList: true,
      subtree: true,
      characterData: true,
      attributes: true,
      attributeFilter: ["disabled", "aria-disabled", "aria-label"],
    });
  };
  if (document.documentElement) startObserver();
  else document.addEventListener("DOMContentLoaded", startObserver, { once: true });
})();
