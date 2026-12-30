import { listen } from "@tauri-apps/api/event";
import { useLayoutEffect, useRef, type RefObject } from "react";
import {
  browserRuntimeResumeEvent,
  isBrowserLayoutMoving,
  onBrowserSettled,
} from "@/features/app-windows";
import { appZoomChangedEvent } from "@/shared/hooks/use_app_zoom";
import { hasTauriInternals } from "@/shared/platform/tauri";
import type { PagePresentation } from "@/features/browser/settings/browser_display";
import {
  hideAdoptedBrowserPage,
  showAdoptedBrowserPage,
} from "@/features/browser/webviews/browser_adopted_pages";
import { visibleBrowserBounds } from "@/features/browser/webviews/browser_host_bounds";
import { hostShown } from "@/features/browser/webviews/host_shown";
import { useBrowserTabs } from "./browser_tabs";
import { livePage } from "./web_pages";
import { requestBrowserWebviewLayoutByRuntimeId } from "@/features/browser/webviews/browser_runtime_sync";

/** The person switched to a tab whose page is already there to take this one's place. */
function anotherTabIsReady(viewId: string) {
  const next = livePage(useBrowserTabs.getState().active);
  return Boolean(next?.view && next.view !== viewId && !next.creating && !next.failure);
}

export const webPageKey = (viewId: string) => `web-page:${viewId}`;

export function usePageGeometry(
  hostRef: RefObject<HTMLDivElement | null>,
  viewId: string,
  presentation?: PagePresentation,
) {
  const display = useRef(presentation);
  const refresh = useRef<(() => void) | undefined>(undefined);
  useLayoutEffect(() => {
    display.current = presentation;
    refresh.current?.();
  }, [presentation]);
  useLayoutEffect(() => {
    if (!viewId) return;
    let disposed = false;
    let frame = 0;
    let shown = false;
    let nativeResize = false;
    const synchronize = () => {
      frame = 0;
      if (disposed || nativeResize) return;
      const host = hostRef.current;
      const bounds = host && hostShown(host) ? visibleBrowserBounds(host) : null;
      if (!bounds) {
        if (shown) void hideAdoptedBrowserPage(viewId);
        shown = false;
        return;
      }
      if (isBrowserLayoutMoving()) return;
      shown = true;
      const placement = display.current ? { ...bounds, presentation: display.current } : bounds;
      void showAdoptedBrowserPage(viewId, webPageKey(viewId), placement).catch(() => undefined);
    };
    const schedule = () => {
      if (!disposed && !nativeResize && !frame) frame = window.requestAnimationFrame(synchronize);
    };
    refresh.current = schedule;
    const host = hostRef.current;
    const resize = new ResizeObserver(schedule);
    if (host) resize.observe(host);
    const scrolled = (event: Event) => {
      if (
        !hostRef.current ||
        (event.target instanceof Node && event.target.contains(hostRef.current))
      )
        schedule();
    };
    const dialogs = new MutationObserver(schedule);
    dialogs.observe(document.body, {
      subtree: true,
      attributes: true,
      attributeFilter: ["aria-hidden", "inert", "hidden", "data-tab-kept"],
    });
    const tabPanel = host?.closest('[role="tabpanel"]');
    const panelObserver = tabPanel ? new MutationObserver(schedule) : null;
    if (tabPanel && panelObserver) {
      panelObserver.observe(tabPanel, { attributes: true, attributeFilter: ["class", "style"] });
    }
    const recover = () => requestBrowserWebviewLayoutByRuntimeId(viewId);
    const stopSettled = onBrowserSettled(schedule);
    // AppKit owns the attached page during a window drag. Always remeasure
    // afterward, even if the final DOM bounds match the pre-drag cache.
    const stopResize = hasTauriInternals()
      ? listen<{ id: string; resizing: boolean }>("misty://browser-live-resize", ({ payload }) => {
          if (disposed || payload.id !== viewId) return;
          nativeResize = payload.resizing;
          if (!nativeResize) recover();
        })
      : null;
    const stopCdpReady = hasTauriInternals()
      ? listen<{ id: string }>("misty://browser-cdp-ready", ({ payload }) => {
          if (!disposed && payload.id === viewId) recover();
        })
      : null;
    window.addEventListener("resize", schedule);
    window.addEventListener("scroll", scrolled, true);
    window.addEventListener(browserRuntimeResumeEvent, schedule);
    window.addEventListener(appZoomChangedEvent, schedule);
    window.addEventListener("misty:workspace-geometry-changed", recover);
    window.visualViewport?.addEventListener("resize", schedule);
    window.visualViewport?.addEventListener("scroll", schedule);
    document.addEventListener("visibilitychange", schedule);
    synchronize();
    return () => {
      disposed = true;
      refresh.current = undefined;
      if (frame) window.cancelAnimationFrame(frame);
      resize.disconnect();
      dialogs.disconnect();
      panelObserver?.disconnect();
      stopSettled();
      if (stopResize) void stopResize.then((end) => end()).catch(() => undefined);
      if (stopCdpReady) void stopCdpReady.then((end) => end()).catch(() => undefined);
      window.removeEventListener("resize", schedule);
      window.removeEventListener("scroll", scrolled, true);
      window.removeEventListener(browserRuntimeResumeEvent, schedule);
      window.removeEventListener(appZoomChangedEvent, schedule);
      window.removeEventListener("misty:workspace-geometry-changed", recover);
      window.visualViewport?.removeEventListener("resize", schedule);
      window.visualViewport?.removeEventListener("scroll", schedule);
      document.removeEventListener("visibilitychange", schedule);
      if (shown) void hideAdoptedBrowserPage(viewId, 0, anotherTabIsReady(viewId));
    };
  }, [hostRef, viewId]);
}
