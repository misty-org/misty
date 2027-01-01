import { listen } from "@tauri-apps/api/event";
import { useLayoutEffect, useRef, type RefObject } from "react";
import { isBrowserLayoutMoving } from "@app/windows";
import { hasTauriInternals } from "@shared/platform/tauri";
import type { PagePresentation } from "@features/browser/settings/browserDisplay";
import {
  hideAdoptedBrowserPage,
  showAdoptedBrowserPage,
} from "@features/browser/webviews/browserAdoptedPages";
import { visibleBrowserBounds } from "@features/browser/webviews/browserHostBounds";
import { hostShown } from "@features/browser/webviews/hostShown";
import { watchHostBounds } from "@features/browser/webviews/watchHostBounds";
import { useBrowserTabs } from "./browserTabs";
import { livePage } from "./webPages";
import { requestBrowserWebviewLayoutByRuntimeId } from "@features/browser/webviews/browserRuntimeSync";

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
    const stopWatching = watchHostBounds(hostRef, viewId, schedule);
    const tabPanel = host?.closest('[role="tabpanel"]');
    const panelObserver = tabPanel ? new MutationObserver(schedule) : null;
    if (tabPanel && panelObserver) {
      panelObserver.observe(tabPanel, { attributes: true, attributeFilter: ["class", "style"] });
    }
    const recover = () => requestBrowserWebviewLayoutByRuntimeId(viewId);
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
    synchronize();
    return () => {
      disposed = true;
      refresh.current = undefined;
      if (frame) window.cancelAnimationFrame(frame);
      stopWatching();
      panelObserver?.disconnect();
      if (stopResize) void stopResize.then((end) => end()).catch(() => undefined);
      if (stopCdpReady) void stopCdpReady.then((end) => end()).catch(() => undefined);
      if (shown) void hideAdoptedBrowserPage(viewId, 0, anotherTabIsReady(viewId));
    };
  }, [hostRef, viewId]);
}
