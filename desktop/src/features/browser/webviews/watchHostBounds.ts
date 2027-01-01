import type { RefObject } from "react";
import { browserRuntimeResumeEvent, onBrowserSettled } from "@app/windows";
import { appZoomChangedEvent } from "@shared/hooks/useAppZoom";
import { requestBrowserWebviewLayoutByRuntimeId } from "./browserRuntimeSync";

/** Calls `schedule` whenever a web page's place in the window may have moved or been covered. */
export function watchHostBounds(
  hostRef: RefObject<HTMLDivElement | null>,
  viewId: string,
  schedule: () => void,
): () => void {
  const resize = new ResizeObserver(schedule);
  if (hostRef.current) resize.observe(hostRef.current);
  const dialogs = new MutationObserver(schedule);
  dialogs.observe(document.body, {
    subtree: true,
    attributes: true,
    attributeFilter: ["aria-hidden", "inert", "hidden", "data-tab-kept"],
  });
  const stopSettled = onBrowserSettled(schedule);

  const listening = new AbortController();
  const { signal } = listening;
  const scrolled = (event: Event) => {
    const host = hostRef.current;
    if (!host || (event.target instanceof Node && event.target.contains(host))) schedule();
  };
  window.addEventListener("resize", schedule, { signal });
  window.addEventListener("scroll", scrolled, { capture: true, signal });
  window.addEventListener(browserRuntimeResumeEvent, schedule, { signal });
  window.addEventListener(appZoomChangedEvent, schedule, { signal });
  window.addEventListener(
    "misty:workspace-geometry-changed",
    () => requestBrowserWebviewLayoutByRuntimeId(viewId),
    { signal },
  );
  window.visualViewport?.addEventListener("resize", schedule, { signal });
  window.visualViewport?.addEventListener("scroll", schedule, { signal });
  document.addEventListener("visibilitychange", schedule, { signal });

  return () => {
    listening.abort();
    resize.disconnect();
    dialogs.disconnect();
    stopSettled();
  };
}
