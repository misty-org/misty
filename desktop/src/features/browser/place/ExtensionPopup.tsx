import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { useEffect } from "react";
import { notify } from "@misty-ui/desktop";
import { getAppliedAppRenderScale } from "@/shared/hooks/useAppZoom";
import { addTab, browserStore, useBrowserTabs } from "./browserTabs";
import { closeExtension, useExtensions, type PopupAnchor } from "./extensions";
import { livePage } from "./webPages";

const gap = 6;

/** Beside what opened it, and always whole inside the window. Sizes are the page's own pixels. */
export function popupBounds(anchor: PopupAnchor, width: number, height: number) {
  const scale = getAppliedAppRenderScale();
  const right = window.innerWidth * scale;
  const bottom = window.innerHeight * scale;
  width = Math.min(width, Math.max(1, right - 2 * gap));
  height = Math.min(height, Math.max(1, bottom - 2 * gap));
  const below = anchor.bottom * scale + gap;
  const fits = below + height + gap <= bottom;
  return {
    x: Math.round(Math.max(gap, Math.min(anchor.left * scale, right - width - gap))),
    y: Math.round(fits ? below : Math.max(gap, anchor.top * scale - height - gap)),
    width,
    height,
  };
}

/** The clicked button in the window's own pixels, for Chrome's popup to open beside. */
function buttonBounds({ left, top, right, bottom }: PopupAnchor) {
  const scale = getAppliedAppRenderScale();
  return {
    x: left * scale,
    y: top * scale,
    width: Math.max(1, (right - left) * scale),
    height: Math.max(1, (bottom - top) * scale),
  };
}

/** A page goes behind Misty's window while a menu is open, and a popup would go with it. */
async function menusClosed() {
  const until = Date.now() + 1000;
  while (document.documentElement.hasAttribute("data-browser-overlay-active") && Date.now() < until)
    await new Promise((done) => setTimeout(done, 16));
}

/** Shows an extension's own page over the Browser until the person does something else. */
export function ExtensionPopup() {
  const popup = useExtensions((state) => state.popup);
  useEffect(() => {
    if (!popup) return;
    let id = "";
    let ended = false;
    const place = (width: number, height: number) =>
      invoke("browser_extension_place", { id, bounds: popupBounds(popup.anchor, width, height) });
    const opened = Promise.all([
      listen<{ id: string; width: number; height: number }>(
        "misty://extension-size",
        ({ payload }) => {
          if (payload.id === id) void place(payload.width, payload.height).catch(() => undefined);
        },
      ),
      listen<{ id: string }>("misty://browser-closed", ({ payload }) => {
        if (payload.id === id) closeExtension();
      }),
      listen<{ id: string }>("misty://browser-focus", ({ payload }) => {
        if (id && payload.id !== id) closeExtension();
      }),
      listen<{ sourceTabId: string; url: string }>("misty://browser-popup", ({ payload }) => {
        if (payload.sourceTabId !== id || !/^https?:/i.test(payload.url)) return;
        addTab(payload.url);
        closeExtension();
      }),
    ]);
    const [width, height] = popup.options ? [720, 560] : [25, 25];
    void opened
      .then(menusClosed)
      .then(() =>
        invoke<string | null>("browser_extension_open", {
          request: {
            store: browserStore(),
            extensionId: popup.extension.id,
            page: livePage(useBrowserTabs.getState().active)?.view || null,
            options: popup.options,
            bounds: popupBounds(popup.anchor, width!, height!),
            button: buttonBounds(popup.anchor),
          },
        }),
      )
      .then(
        (made) => {
          // Chrome shows the popup itself, and closes it when the person does something else.
          if (!made) return closeExtension();
          id = made;
          if (ended) void invoke("browser_extension_close", { id }).catch(() => undefined);
        },
        (error: unknown) => {
          notify({
            message: typeof error === "string" ? error : "The extension couldn't open.",
            tone: "error",
          });
          closeExtension();
        },
      );
    const away = () => closeExtension();
    const key = (event: KeyboardEvent) => event.key === "Escape" && closeExtension();
    window.addEventListener("pointerdown", away, true);
    window.addEventListener("resize", away);
    window.addEventListener("keydown", key, true);
    const stopTabs = useBrowserTabs.subscribe((state, before) => {
      if (state.active !== before.active) closeExtension();
    });
    return () => {
      ended = true;
      window.removeEventListener("pointerdown", away, true);
      window.removeEventListener("resize", away);
      window.removeEventListener("keydown", key, true);
      stopTabs();
      void opened.then((stops) => stops.forEach((stop) => stop())).catch(() => undefined);
      if (id) void invoke("browser_extension_close", { id }).catch(() => undefined);
    };
  }, [popup]);
  return null;
}
