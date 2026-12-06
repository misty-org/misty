import { listen } from "@tauri-apps/api/event";
import { useEffect, useSyncExternalStore } from "react";
import { invoke } from "@/native";
import { hasTauriInternals } from "@/shared/platform/tauri";
import { downloadPaused, downloadStopped } from "@/shared/lib/download_interrupted";

export interface InstalledApp {
  app_id: string;
  version: string;
  permissions: string[];
  installed_at: number;
}

export interface AppBundleSource {
  url: string;
  sha256: string;
  wrap?: unknown;
}

interface Entry {
  apps: InstalledApp[] | null;
  error: string;
}

export interface AppDownload {
  received: number;
  total: number;
  paused?: boolean;
}

interface HeldRequest {
  version: string;
  permissions: string[];
  source?: AppBundleSource;
}

const held: Record<string, HeldRequest> = {};

const listeners = new Set<() => void>();
let entry: Entry = { apps: null, error: "" };
let loading: Promise<void> | null = null;
let again = false;
let watching = false;
let downloads: Record<string, AppDownload> = {};

const setDownload = (appId: string, progress: AppDownload | null) => {
  const next = { ...downloads };
  if (progress) next[appId] = progress;
  else delete next[appId];
  downloads = next;
  for (const listener of [...listeners]) listener();
};

const write = (next: Entry) => {
  entry = next;
  for (const listener of [...listeners]) listener();
};

const subscribe = (listener: () => void) => {
  listeners.add(listener);
  return () => listeners.delete(listener);
};

function load(): Promise<void> {
  if (loading) {
    again = true;
    return loading;
  }
  loading = (async () => {
    try {
      const apps = await invoke<InstalledApp[]>("apps_installed");
      if (JSON.stringify(apps) !== JSON.stringify(entry.apps) || entry.error)
        write({ apps, error: "" });
    } catch (reason) {
      write({
        apps: entry.apps,
        error:
          reason instanceof Error
            ? reason.message
            : String(reason || "The apps couldn't be loaded."),
      });
    } finally {
      loading = null;
    }
    if (again) {
      again = false;
      await load();
    }
  })();
  return loading;
}

function watch() {
  if (watching || !hasTauriInternals()) return;
  watching = true;
  void listen("misty://apps-changed", () => void load()).catch(() => {
    watching = false;
  });
  void listen<{ appId: string } & AppDownload>("misty://apps-download", ({ payload }) => {
    if (downloads[payload.appId])
      setDownload(payload.appId, { received: payload.received, total: payload.total });
  });
}

const downloadSnapshot = () => downloads;

export const installedApps = {
  reload: () => void load(),
  async install(
    appId: string,
    version: string,
    permissions: string[],
    source?: AppBundleSource,
  ): Promise<InstalledApp | null> {
    const before = downloads[appId];
    setDownload(appId, { received: before?.received ?? 0, total: before?.total ?? 0 });
    let saved: InstalledApp;
    try {
      saved = await invoke<InstalledApp>("apps_install", {
        appId,
        version,
        permissions,
        source: source ?? null,
      });
    } catch (reason) {
      if (downloadPaused(reason)) {
        held[appId] = { version, permissions, source };
        const now = downloads[appId];
        setDownload(appId, { received: now?.received ?? 0, total: now?.total ?? 0, paused: true });
        return null;
      }
      delete held[appId];
      setDownload(appId, null);
      if (downloadStopped(reason)) return null;
      throw reason;
    }
    delete held[appId];
    setDownload(appId, null);
    write({
      apps: [...(entry.apps ?? []).filter((app) => app.app_id !== appId), saved],
      error: "",
    });
    return saved;
  },
  pause(appId: string) {
    return invoke<void>("apps_download_pause", { appId });
  },
  resume(appId: string) {
    const request = held[appId];
    if (!request) return Promise.resolve(null);
    return installedApps.install(appId, request.version, request.permissions, request.source);
  },
  async stop(appId: string) {
    const request = held[appId];
    await invoke<void>("apps_download_stop", { appId, version: request?.version ?? "" });
    if (downloads[appId]?.paused) {
      delete held[appId];
      setDownload(appId, null);
    }
  },
  async remove(appId: string) {
    await invoke("apps_remove", { appId });
    write({ apps: (entry.apps ?? []).filter((app) => app.app_id !== appId), error: entry.error });
  },
};

export function useAppDownloads(): Record<string, AppDownload> {
  useEffect(() => watch(), []);
  return useSyncExternalStore(subscribe, downloadSnapshot, downloadSnapshot);
}

export function useInstalledApps() {
  const now = useSyncExternalStore(
    subscribe,
    () => entry,
    () => entry,
  );
  useEffect(() => {
    watch();
    if (entry.apps === null) void load();
  }, []);
  return {
    apps: now.apps,
    error: now.error,
    reload: installedApps.reload,
    install: installedApps.install,
    pause: installedApps.pause,
    resume: installedApps.resume,
    stop: installedApps.stop,
    remove: installedApps.remove,
  };
}
