import { useLayoutEffect, useRef, type RefObject } from "react";
import { isBrowserLayoutMoving, type BrowserBounds } from "@app/windows";
import {
  hideAdoptedBrowserPage,
  showAdoptedBrowserPage,
  visibleBrowserBounds,
  watchHostBounds,
} from "@features/browser";

export const agentPageKey = (viewId: string) =>
  viewId.startsWith("preview-") ? `preview-page:${viewId}` : `agent-page:${viewId}`;

export function agentPageHostShown(host: HTMLElement): boolean {
  if (host.closest("[data-tab-kept], [hidden]")) return false;
  return (
    typeof host.checkVisibility !== "function" || host.checkVisibility({ visibilityProperty: true })
  );
}

export function useAgentPageGeometry(
  hostRef: RefObject<HTMLDivElement | null>,
  viewId: string,
  {
    handoff = false,
    presentation,
  }: {
    /** The next tab takes this one's place, so it stays up until then. */
    handoff?: boolean;
    presentation?: BrowserBounds["presentation"];
  } = {},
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
    const synchronize = () => {
      frame = 0;
      if (disposed) return;
      const host = hostRef.current;
      const bounds = host && agentPageHostShown(host) ? visibleBrowserBounds(host) : null;
      if (!bounds) {
        // An occluded window may temporarily report zero dimensions. Keep the
        // last placement until the window returns, unless the tab actually left.
        if (host?.isConnected && document.hidden && !host.closest("[data-tab-kept], [hidden]"))
          return;
        if (shown) void hideAdoptedBrowserPage(viewId);
        shown = false;
        return;
      }
      if (isBrowserLayoutMoving()) return;
      shown = true;
      const placement = display.current ? { ...bounds, presentation: display.current } : bounds;
      void showAdoptedBrowserPage(viewId, agentPageKey(viewId), placement).catch(() => undefined);
    };
    const schedule = () => {
      if (!disposed && !frame) frame = window.requestAnimationFrame(synchronize);
    };
    const host = hostRef.current;
    refresh.current = schedule;
    const stopWatching = watchHostBounds(hostRef, viewId, schedule);
    schedule();
    const timers = [50, 200, 600].map((delay) => window.setTimeout(schedule, delay));
    return () => {
      disposed = true;
      refresh.current = undefined;
      if (frame) window.cancelAnimationFrame(frame);
      timers.forEach((timer) => window.clearTimeout(timer));
      stopWatching();
      queueMicrotask(() => {
        const switching = handoff && host?.isConnected === true && agentPageHostShown(host);
        void hideAdoptedBrowserPage(viewId, switching ? 120 : 0);
      });
    };
  }, [hostRef, viewId, handoff]);
}
