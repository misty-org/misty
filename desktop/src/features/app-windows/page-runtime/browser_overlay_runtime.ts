import { invoke } from "@tauri-apps/api/core";
import { checkBrowserOverlayTransparency } from "./browser_overlay_guard";
import { notifyBrowserSettled } from "./browser_switch_handoff";
import {
  browserWebviewSuspensions,
  desiredVisibleRuntimeIds,
  visibleRuntimeIds,
} from "./browser_runtime_sets";

let browserOverlayQueue = Promise.resolve();
let browserPointerGestureActive = false;
let browserOverlayResumeGeneration = 0;
let browserOverlayActive = false;

export function isBrowserLayoutMoving(): boolean {
  return browserWebviewSuspensions.has("docking-layout");
}

export function setBrowserWebviewsSuspended(suspended: boolean, reason = "default"): void {
  const wasSuspended = browserWebviewSuspensions.size > 0;
  if (suspended) browserOverlayResumeGeneration += 1;
  if (suspended) browserWebviewSuspensions.add(reason);
  else if (browserWebviewSuspensions.delete(reason) && reason === "docking-layout")
    notifyBrowserSettled();
  const isSuspended = browserWebviewSuspensions.size > 0;
  if (isSuspended && !wasSuspended) {
    setBrowserOverlayActive(true);
  } else if (!isSuspended && wasSuspended && typeof window !== "undefined") {
    scheduleBrowserOverlayResume();
  }
}

export function reconcileBrowserOverlayState(): void {
  browserPointerGestureActive = false;
  browserOverlayResumeGeneration += 1;
  setBrowserOverlayActive(browserWebviewSuspensions.size > 0);
}

export function setBrowserPointerGestureActive(active: boolean): void {
  const wasActive = browserPointerGestureActive;
  browserPointerGestureActive = active;
  if (wasActive && !active && browserOverlayActive && browserWebviewSuspensions.size === 0) {
    scheduleBrowserOverlayResume();
  }
}

function scheduleBrowserOverlayResume(): void {
  if (typeof window === "undefined" || browserPointerGestureActive || !browserOverlayActive) return;
  const generation = ++browserOverlayResumeGeneration;
  window.requestAnimationFrame(() => {
    window.requestAnimationFrame(() => {
      if (
        generation !== browserOverlayResumeGeneration ||
        browserPointerGestureActive ||
        browserWebviewSuspensions.size > 0
      ) {
        return;
      }
      setBrowserOverlayActive(false);
    });
  });
}

function hasActiveNativeBrowserPages(): boolean {
  if (visibleRuntimeIds.size > 0 || desiredVisibleRuntimeIds.size > 0) return true;
  if (typeof document === "undefined") return false;
  return document.documentElement.hasAttribute("data-browser-page-presented");
}

function setBrowserOverlayActive(active: boolean): void {
  if (active && !browserOverlayActive && !hasActiveNativeBrowserPages()) return;
  if (!active && !browserOverlayActive) return;
  browserOverlayActive = active;
  if (active && typeof document !== "undefined") {
    document.documentElement.toggleAttribute("data-browser-overlay-active", true);
    checkBrowserOverlayTransparency();
  }
  browserOverlayQueue = browserOverlayQueue
    .catch(() => undefined)
    .then(async () => {
      if (browserOverlayActive !== active) return;
      await invoke<void>("browser_webviews_set_overlay_active", { active }).catch(() => undefined);
      if (!active && !browserOverlayActive && typeof document !== "undefined")
        document.documentElement.toggleAttribute("data-browser-overlay-active", false);
    });
}
