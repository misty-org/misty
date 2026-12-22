import { useBrowserRuntimeStore } from "./browser_runtime_store";
import type { BrowserBounds } from "./page_runtime_types";

export const visibleRuntimeIds = new Set<string>();
export const desiredVisibleRuntimeIds = new Set<string>();
export const lastBounds = new Map<string, string>();
export const browserWebviewSuspensions = new Set<string>();

export const browserRuntimeResumeEvent = "misty:browser-runtime-resume";

export const runtimeQueues = new Map<string, Promise<void>>();

export const adoptedPages = new Map<string, string>();
export const keepLiveRuntimeIds = new Set<string>();

export function setBrowserRuntimeKeepLive(runtimeId: string, keepLive: boolean): void {
  if (keepLive) keepLiveRuntimeIds.add(runtimeId);
  else keepLiveRuntimeIds.delete(runtimeId);
}

export const hideRequest = (id: string) => ({ id, keepLive: keepLiveRuntimeIds.has(id) });

export function setBrowserPagePresented(runtimeId: string, presented: boolean): void {
  const key = adoptedPages.get(runtimeId);
  if (key) useBrowserRuntimeStore.getState().setPresented(key, presented);
}

export function serializeBounds(bounds: BrowserBounds, nativeLiveResize = false): string {
  return [
    bounds.x,
    bounds.y,
    bounds.width,
    bounds.height,
    nativeLiveResize ? 1 : 0,
    ...(bounds.cornerRadii ?? []),
  ]
    .map((value) => String(Math.round(value * 2) / 2))
    .concat(bounds.cornerColor ? [bounds.cornerColor] : [])
    .concat(bounds.presentation ? [JSON.stringify(bounds.presentation)] : [])
    .join(":");
}

export function enqueue(id: string, operation: () => Promise<void>): Promise<void> {
  // All personal tabs share a single native viewport in this window. An old
  // reconcile must finish before the next tab is shown. Split agent panes
  // and previews still have independent queues.
  const queue = id.startsWith("page-") ? "personal-browser" : id;
  const pending = runtimeQueues.get(queue) ?? Promise.resolve();
  const next = pending.catch(() => undefined).then(operation);
  runtimeQueues.set(queue, next);
  const cleanup = () => {
    if (runtimeQueues.get(queue) === next) runtimeQueues.delete(queue);
  };
  void next.then(cleanup, cleanup);
  return next;
}
