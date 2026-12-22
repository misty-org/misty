import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { useCallback, useEffect, useState } from "react";
import type { BrowserDownloadItem } from "@misty/ui";

export interface CefRuntimeStatus {
  initialized: boolean;
  frameworkAvailable: boolean;
  cdpProxyAddr: string | null;
  activeTabs: number;
  profilesRoot: string;
}

export interface ScopedCdpGrant {
  token: string;
  agentId: string;
  runId: string;
  allowedTabIds: string[];
  wsUrl: string;
}

function isTauriDesktop(): boolean {
  return typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;
}

export interface BrowserDownload extends BrowserDownloadItem {
  url: string;
  startedAt: string;
}

/** One person's downloads. `store` is their own browser profile. */
export function useCefDownloads(store: string) {
  const [downloads, setDownloads] = useState<BrowserDownload[]>([]);

  const refresh = useCallback(async () => {
    if (!isTauriDesktop()) return;
    try {
      const list = await invoke<BrowserDownload[]>("browser_downloads_list", { store });
      if (Array.isArray(list)) setDownloads(list);
    } catch {
      // Non-desktop environment
    }
  }, [store]);

  useEffect(() => {
    if (!isTauriDesktop()) return;
    void refresh();
    let unlisten: (() => void) | undefined;
    void listen<BrowserDownloadItem>("misty://browser-download-progress", () => {
      void refresh();
    })
      .then((fn) => {
        unlisten = fn;
      })
      .catch(() => undefined);
    return () => unlisten?.();
  }, [refresh]);

  const control = useCallback(
    async (action: string, id?: string) => {
      try {
        const next = await invoke<BrowserDownload[]>("browser_download_control", {
          store,
          id: id ?? null,
          action,
        });
        if (Array.isArray(next)) setDownloads(next);
      } catch {
        // It ended in the meantime, so show where it ended up.
        await refresh();
      }
    },
    [store, refresh],
  );

  return {
    downloads,
    pause: (id: string) => void control("pause", id),
    resume: (id: string) => void control("resume", id),
    cancel: (id: string) => void control("cancel", id),
    remove: (id: string) => void control("remove", id),
    clearCompleted: () => void control("clear_completed"),
  };
}

export async function setAgentTakeControl(tabId: string, humanInControl: boolean) {
  return invoke("browser_agent_take_control", { tabId, humanInControl });
}

export async function toggleBrowserDevTools(tabId: string, open: boolean) {
  return invoke("browser_devtools_toggle", { tabId, open });
}

export async function createScopedCdpGrant(
  agentId: string,
  runId: string,
  allowedTabIds: string[],
): Promise<ScopedCdpGrant> {
  return invoke<ScopedCdpGrant>("browser_cdp_grant_create", {
    agentId,
    runId,
    allowedTabIds,
  });
}

export async function revokeScopedCdpGrant(token: string) {
  return invoke("browser_cdp_grant_revoke", { token });
}

/**
 * Detect whether a browser URL is a Chrome Web Store extension detail page
 * (`https://chromewebstore.google.com/detail/<slug>/<32-char-id>` or legacy
 * `https://chrome.google.com/webstore/detail/<slug>/<32-char-id>`).
 */
export function parseChromeWebStorePage(
  rawUrl?: string,
): { storeId: string; displayName?: string } | null {
  if (!rawUrl) return null;
  try {
    const url = new URL(rawUrl);
    const host = url.hostname.toLowerCase();
    if (host !== "chromewebstore.google.com" && host !== "chrome.google.com") return null;
    const segments = url.pathname.split("/").filter(Boolean);
    const idIndex = segments.findIndex((seg) => /^[a-p]{32}$/i.test(seg));
    if (idIndex < 0) return null;
    const storeId = segments[idIndex].toLowerCase();
    const prev = idIndex > 0 ? segments[idIndex - 1] : undefined;
    const displayName =
      prev && prev !== "detail"
        ? decodeURIComponent(prev)
            .replace(/[-_]+/g, " ")
            .replace(/\b\w/g, (c) => c.toUpperCase())
        : undefined;
    return { storeId, displayName };
  } catch {
    return null;
  }
}

export async function getCefRuntimeStatus(): Promise<CefRuntimeStatus> {
  return invoke<CefRuntimeStatus>("browser_cef_status");
}
