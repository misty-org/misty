import { invoke } from "@tauri-apps/api/core";
import {
  adoptedPages,
  desiredVisibleRuntimeIds,
  enqueue,
  lastBounds,
  serializeBounds,
  setBrowserPagePresented,
  visibleRuntimeIds,
} from "@/features/app-windows";
import { cancelDeferredHide } from "@/features/app-windows";
import { hideBrowserRuntime, presentReconciledPage } from "./browser_runtime_visibility";
import type { BrowserBounds } from "@/features/app-windows";
import type { PagePresentation } from "@/features/browser/settings/browser_display";

export type AdoptedBrowserBounds = BrowserBounds & { presentation?: PagePresentation };

const adoptedBounds = new Map<string, AdoptedBrowserBounds>();

export function showAdoptedBrowserPage(
  runtimeId: string,
  presentedKey: string,
  bounds: AdoptedBrowserBounds,
): Promise<void> {
  adoptedPages.set(runtimeId, presentedKey);
  desiredVisibleRuntimeIds.add(runtimeId);
  cancelDeferredHide(runtimeId);
  if (
    !adoptedBounds.has(runtimeId) &&
    visibleRuntimeIds.has(runtimeId) &&
    lastBounds.get(runtimeId) === serializeBounds(bounds)
  )
    return Promise.resolve();
  const queued = adoptedBounds.has(runtimeId);
  adoptedBounds.set(runtimeId, bounds);
  if (queued) return Promise.resolve();
  return enqueue(runtimeId, async () => {
    const latest = adoptedBounds.get(runtimeId);
    adoptedBounds.delete(runtimeId);
    if (!latest || !adoptedPages.has(runtimeId) || !desiredVisibleRuntimeIds.has(runtimeId)) return;
    // An in-flight resize invalidates the previous frame even if the host snaps back.
    lastBounds.delete(runtimeId);
    const exists = await invoke<boolean>("browser_webview_reconcile", {
      request: { id: runtimeId, ...latest },
    });
    if (!exists) {
      visibleRuntimeIds.delete(runtimeId);
      lastBounds.delete(runtimeId);
      setBrowserPagePresented(runtimeId, false);
      return;
    }
    lastBounds.set(runtimeId, serializeBounds(latest));
    await presentReconciledPage(runtimeId);
  });
}

export function hideAdoptedBrowserPage(
  runtimeId: string,
  graceMs = 0,
  replaced = false,
): Promise<void> {
  if (!adoptedPages.has(runtimeId)) return Promise.resolve();
  adoptedBounds.delete(runtimeId);
  return hideBrowserRuntime(runtimeId, graceMs, replaced).then(() => {
    if (desiredVisibleRuntimeIds.has(runtimeId)) return;
    adoptedPages.delete(runtimeId);
    lastBounds.delete(runtimeId);
  });
}
