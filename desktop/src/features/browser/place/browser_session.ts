import { useLayoutEffect } from "react";
import { hasTauriInternals } from "@/shared/platform/tauri";
import {
  openBrowserFor,
  browserSettingsReady,
  useBrowserOwner,
  useBrowserTabs,
} from "./browser_tabs";
import { livePage, useLivePages, wakePage } from "./web_pages";

/** Keep the selected page first. Pace background starts until loads finish,
 * releasing a slot even if a site never sends a load-end event. */
export function warmBrowserTabs(owner: string) {
  const loading = new Map<string, number>();
  let timer: ReturnType<typeof setTimeout> | undefined;
  const schedule = () => {
    timer ??= setTimeout(pump, 0);
  };
  function pump() {
    timer = undefined;
    const state = useBrowserTabs.getState();
    if (state.owner !== owner) return;
    const now = Date.now();
    for (const [id, deadline] of loading) {
      if (!livePage(id)?.loading || deadline <= now) loading.delete(id);
    }
    const cold = state.tabs.filter(({ id }) => !livePage(id));
    if (!cold.length) return;
    const tab =
      cold.find(({ id }) => id === state.active) ?? cold.sort((a, b) => b.usedAt - a.usedAt)[0]!;
    if (loading.size >= 3 && tab.id !== state.active) {
      timer = setTimeout(pump, Math.max(1, Math.min(...loading.values()) - now));
      return;
    }
    loading.set(tab.id, now + 15000);
    void wakePage(tab.id, null);
    schedule();
  }
  const refresh = () => {
    clearTimeout(timer);
    timer = undefined;
    schedule();
  };
  const stopTabs = useBrowserTabs.subscribe(refresh);
  const stopPages = useLivePages.subscribe(refresh);
  schedule();
  return () => {
    stopTabs();
    stopPages();
    clearTimeout(timer);
  };
}

export function useBrowserSession() {
  const owner = useBrowserOwner();
  useLayoutEffect(() => {
    if (owner !== useBrowserTabs.getState().owner) openBrowserFor("");
    if (!owner) return;
    let disposed = false;
    let stop: (() => void) | undefined;
    void browserSettingsReady().then(() => {
      if (disposed) return;
      openBrowserFor(owner);
      if (hasTauriInternals()) stop = warmBrowserTabs(owner);
    });
    return () => {
      disposed = true;
      stop?.();
    };
  }, [owner]);
}
