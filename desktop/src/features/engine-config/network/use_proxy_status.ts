import { useEffect, useState } from "react";
import { isMobileApp } from "@/shared/platform/mobile";
import { hasTauriInternals } from "@/shared/platform/tauri";
import { proxyAPI, type ProxyStatus } from "./api";

export const PROXY_CHANGED_EVENT = "misty:engine-proxy-changed";

const listeners = new Set<() => void>();
let snapshot: ProxyStatus | null = null;
let loaded = false;
let inflight: Promise<void> | null = null;
let generation = 0;
let windowListening = false;

const isDesktopNative = () => hasTauriInternals() && !isMobileApp();

function emit() {
  for (const listener of listeners) listener();
}

function handleWindowEvent() {
  void refreshProxyStatus();
}

function syncWindowListeners() {
  if (typeof window === "undefined") return;
  if (listeners.size > 0 && !windowListening) {
    window.addEventListener(PROXY_CHANGED_EVENT, handleWindowEvent);
    window.addEventListener("online", handleWindowEvent);
    windowListening = true;
  } else if (listeners.size === 0 && windowListening) {
    window.removeEventListener(PROXY_CHANGED_EVENT, handleWindowEvent);
    window.removeEventListener("online", handleWindowEvent);
    windowListening = false;
  }
}

export function refreshProxyStatus(): Promise<void> {
  if (!isDesktopNative()) return Promise.resolve();
  if (inflight) return inflight;
  const currentGen = generation;
  const run = proxyAPI
    .status()
    .then((result) => {
      if (currentGen !== generation) return;
      if (result && typeof result.enabled === "boolean") {
        snapshot = result;
        loaded = true;
        emit();
      }
    })
    .catch(() => {
      // Ignore transient IPC failures so the UI stays responsive.
    })
    .finally(() => {
      if (inflight === run) inflight = null;
    });
  inflight = run;
  return run;
}

export function notifyProxyChanged() {
  generation += 1;
  loaded = false;
  inflight = null;
  if (typeof window !== "undefined") {
    window.dispatchEvent(new Event(PROXY_CHANGED_EVENT));
  }
  if (isDesktopNative()) {
    void refreshProxyStatus();
  }
}

export function useProxyStatus(active = true, options?: { refresh?: boolean }): ProxyStatus | null {
  const native = active && isDesktopNative();
  const refresh = options?.refresh ?? false;
  const [, setTick] = useState(0);

  useEffect(() => {
    if (!native) return;
    const listener = () => setTick((t) => t + 1);
    listeners.add(listener);
    syncWindowListeners();
    if (!loaded || refresh) {
      void refreshProxyStatus();
    }
    return () => {
      listeners.delete(listener);
      syncWindowListeners();
    };
  }, [native, refresh]);

  return native ? snapshot : null;
}

export function resetProxyStatusForTests() {
  listeners.clear();
  syncWindowListeners();
  snapshot = null;
  loaded = false;
  inflight = null;
  generation = 0;
}
