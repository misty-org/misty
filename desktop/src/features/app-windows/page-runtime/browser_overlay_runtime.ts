import { useEffect } from "react";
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
let lastCommittedOverlay: boolean | null = null;

export function isBrowserLayoutMoving(): boolean {
  return browserWebviewSuspensions.has("docking-layout");
}

export function hasBrowserWebviewSuspensions(): boolean {
  return browserWebviewSuspensions.size > 0;
}

export function setBrowserWebviewsSuspended(suspended: boolean, reason = "default"): void {
  const wasSuspended = browserWebviewSuspensions.size > 0;
  if (suspended) browserOverlayResumeGeneration += 1;
  if (suspended) browserWebviewSuspensions.add(reason);
  else if (browserWebviewSuspensions.delete(reason) && reason === "docking-layout")
    notifyBrowserSettled();
  const isSuspended = browserWebviewSuspensions.size > 0;
  if (isSuspended && (!wasSuspended || !browserOverlayActive)) {
    setBrowserOverlayActive(true);
  } else if (
    !isSuspended &&
    (wasSuspended || browserOverlayActive) &&
    typeof window !== "undefined"
  ) {
    scheduleBrowserOverlayResume();
  }
}

/**
 * Declarative reaction-based hook for components that render floating/modal UI over native
 * browser pages. Automatically releases its suspension token on unmount or when `active` clears.
 */
export function useBrowserOverlay(active: boolean, reason: string): void {
  useEffect(() => {
    if (!active) return;
    setBrowserWebviewsSuspended(true, reason);
    return () => setBrowserWebviewsSuspended(false, reason);
  }, [active, reason]);
}

export function reconcileBrowserOverlayState(): void {
  browserPointerGestureActive = false;
  browserOverlayResumeGeneration += 1;
  setBrowserOverlayActive(browserWebviewSuspensions.size > 0, true);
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

function setBrowserOverlayActive(active: boolean, force = false): void {
  if (active && !browserOverlayActive && !hasActiveNativeBrowserPages()) return;
  if (!force && active === browserOverlayActive && lastCommittedOverlay === active) return;
  browserOverlayActive = active;
  if (active && typeof document !== "undefined") {
    document.documentElement.toggleAttribute("data-browser-overlay-active", true);
    checkBrowserOverlayTransparency();
  }
  browserOverlayQueue = browserOverlayQueue
    .catch(() => undefined)
    .then(async () => {
      // Always commit the latest desired state so rapid enter/exit/reenter transitions
      // never leave the native window stack out of sync with the DOM.
      const desired = browserOverlayActive;
      if (!force && lastCommittedOverlay === desired) return;
      lastCommittedOverlay = desired;
      await invoke<void>("browser_webviews_set_overlay_active", { active: desired }).catch(() => {
        lastCommittedOverlay = null;
      });
      if (!desired && !browserOverlayActive && typeof document !== "undefined")
        document.documentElement.toggleAttribute("data-browser-overlay-active", false);
    });
}
