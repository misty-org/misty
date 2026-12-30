import { useCallback } from "react";
import { create } from "zustand";
import { useHostsStore, hostTransportPort, relayHostTransport } from "@/features/account";
import { useCurrentDeviceId } from "@/features/account/remote_devices";
import { useBrowserTabs } from "./browser_tabs";

export interface RemoteBrowserTabRecord {
  tabId: string;
  deviceId: string;
  deviceName: string;
  title: string;
  url: string;
  updatedAt: number;
}

export interface RemoteBrowserFrame {
  pngBase64?: string;
  dataUrl?: string;
  title?: string;
  url?: string;
  isSigninPage?: boolean;
}

const STORAGE_KEY = "misty.remoteBrowserTabs.v1";

function readCached(): RemoteBrowserTabRecord[] {
  try {
    const raw = window.localStorage.getItem(STORAGE_KEY);
    if (!raw) return [];
    const parsed = JSON.parse(raw);
    return Array.isArray(parsed) ? parsed : [];
  } catch {
    return [];
  }
}

function writeCached(items: RemoteBrowserTabRecord[]) {
  try {
    window.localStorage.setItem(STORAGE_KEY, JSON.stringify(items.slice(0, 64)));
  } catch {}
}

interface RemoteBrowserTabsState {
  tabs: RemoteBrowserTabRecord[];
  active: RemoteBrowserTabRecord | null;
  loading: boolean;
  error: string | null;
  setActive(tab: RemoteBrowserTabRecord | null): void;
  setTabs(tabs: RemoteBrowserTabRecord[]): void;
  setLoading(loading: boolean): void;
  setError(error: string | null): void;
}

export const useRemoteBrowserTabsStore = create<RemoteBrowserTabsState>((set) => ({
  tabs: readCached(),
  active: null,
  loading: false,
  error: null,
  setActive: (active) => set({ active }),
  setTabs: (tabs) => {
    writeCached(tabs);
    set({ tabs });
  },
  setLoading: (loading) => set({ loading }),
  setError: (error) => set({ error }),
}));

/** Lists open non-private browser tabs published by other confirmed online computers of this owner. */
export async function refreshRemoteBrowserTabs(
  currentDeviceId: string | undefined,
): Promise<RemoteBrowserTabRecord[]> {
  const store = useRemoteBrowserTabsStore.getState();
  store.setLoading(true);
  store.setError(null);
  try {
    const hosts = useHostsStore
      .getState()
      .devices.filter((device) => device.id !== currentDeviceId && device.online);
    const transport = hostTransportPort.maybe() ?? relayHostTransport;
    if (hosts.length === 0) {
      store.setTabs(store.tabs.filter((t) => hosts.some((h) => h.id === t.deviceId)));
      return useRemoteBrowserTabsStore.getState().tabs;
    }

    const collected: RemoteBrowserTabRecord[] = [];
    await Promise.all(
      hosts.map(async (host) => {
        try {
          const response = await transport.request<{
            tabs?: Array<{ id: string; title?: string; url?: string }>;
          }>(host.id, "host.browsers.list", {});
          for (const item of response?.tabs ?? []) {
            if (!item.url || /^about:|^chrome:|^misty:/i.test(item.url)) continue;
            collected.push({
              tabId: item.id,
              deviceId: host.id,
              deviceName: host.name || host.id,
              title: item.title?.trim() || item.url,
              url: item.url,
              updatedAt: Date.now(),
            });
          }
        } catch {
          // Host may not have any open browser tabs or remote tab bridge enabled yet.
        }
      }),
    );

    store.setTabs(collected);
    return collected;
  } catch (cause) {
    const msg = cause instanceof Error ? cause.message : String(cause);
    store.setError(msg);
    return store.tabs;
  } finally {
    store.setLoading(false);
  }
}

export async function requestRemoteBrowserFrame(
  deviceId: string,
  tabId: string,
): Promise<RemoteBrowserFrame | null> {
  const transport = hostTransportPort.maybe() ?? relayHostTransport;
  try {
    return await transport.request<RemoteBrowserFrame>(deviceId, "host.browser.snapshot", {
      tabId,
    });
  } catch {
    return null;
  }
}

export async function sendRemoteBrowserAction(
  deviceId: string,
  tabId: string,
  action: "back" | "forward" | "reload" | "navigate",
  payload?: { url?: string },
): Promise<void> {
  const transport = hostTransportPort.maybe() ?? relayHostTransport;
  await transport.request(deviceId, "host.browser.action", { tabId, action, ...payload });
}

export function useOtherComputerBrowserTabs() {
  const currentDeviceId = useCurrentDeviceId();
  const hosts = useHostsStore((state) => state.devices);
  const localTabs = useBrowserTabs((state) => state.tabs);
  const remote = useRemoteBrowserTabsStore();
  const otherOnlineHosts = hosts.filter((d) => d.id !== currentDeviceId && d.online);
  const refresh = useCallback(
    () => refreshRemoteBrowserTabs(currentDeviceId ?? undefined),
    [currentDeviceId],
  );
  return {
    currentDeviceId,
    otherOnlineHosts,
    localNonPrivateCount: localTabs.filter((t) => !t.private).length,
    ...remote,
    refresh,
  };
}
