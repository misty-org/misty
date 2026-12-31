import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { useEffect } from "react";
import { browserSearchUrl } from "@/features/browser/browserSearch";
import { parseChromeWebStorePage } from "@/features/browser/useCefBrowser";
import { hasTauriInternals } from "@/shared/platform/tauri";
import { searchEngine } from "./browserActions";
import { addTab, useBrowserTabs, type WebTab } from "./browserTabs";
import { addExtension, removeExtension, useExtensions } from "./extensions";
import { useLivePage } from "./webPages";

/** What the open page asks of Misty: Chrome Web Store installs, and searches for selected text. */
export function useWebPageEvents(tab: WebTab | undefined) {
  const { view, loading } = useLivePage(tab?.id ?? null);
  const extensions = useExtensions((state) => state.items);
  const adding = useExtensions((state) => state.addingId);
  useEffect(() => {
    if (!hasTauriInternals() || !view || !parseChromeWebStorePage(tab?.url)) return;
    const installed = extensions
      .filter((item) => item.enabled && !item.missing)
      .map((item) => item.id);
    void invoke("browser_webstore_sync_state", { tabId: view, installed, adding }).catch(
      () => undefined,
    );
  }, [view, tab?.url, loading, extensions, adding]);
  useEffect(() => {
    if (!hasTauriInternals() || !view) return;
    const listeners = [
      listen<{ id: string; action: "install" | "uninstall"; storeId: string }>(
        "misty://browser-webstore-action",
        ({ payload }) => {
          if (payload.id !== view) return;
          if (payload.action === "install") void addExtension(payload.storeId);
          else if (payload.action === "uninstall") void removeExtension(payload.storeId);
        },
      ),
      listen<{ id: string; text: string }>("misty://browser-search", ({ payload }) => {
        const url = browserSearchUrl(payload.text, searchEngine());
        if (payload.id === view && url)
          addTab(url, { after: useBrowserTabs.getState().active ?? undefined });
      }),
    ];
    return () => {
      for (const listener of listeners) void listener.then((stop) => stop()).catch(() => undefined);
    };
  }, [view]);
}
