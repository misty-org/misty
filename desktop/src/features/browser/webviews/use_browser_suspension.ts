import { useEffect } from "react";
import { syncBrowserBackdrop } from "./browser_backdrop";
import {
  browserBlockingOverlayOpen,
  browserNoticeShown,
  collectTrackedOverlayElements,
  hasBrowserWebviewSuspensions,
  isOverlayRelevantNode,
  reconcileBrowserOverlayState,
  setBrowserPointerGestureActive,
  setBrowserWebviewsSuspended,
} from "@/features/app-windows";

export function useBrowserPointerSuspension(): void {
  useEffect(() => {
    const reorder = (event: Event) =>
      setBrowserWebviewsSuspended((event as CustomEvent<boolean>).detail, "pointer-reorder");
    window.addEventListener("misty:pointer-reorder", reorder);
    const beginPointerGesture = () => setBrowserPointerGestureActive(true);
    const endPointerGesture = () => setBrowserPointerGestureActive(false);
    const reconcilePointerGesture = (event: PointerEvent) => {
      if (event.buttons === 0) endPointerGesture();
    };
    window.addEventListener("pointerdown", beginPointerGesture, true);
    window.addEventListener("pointerup", endPointerGesture, true);
    window.addEventListener("mouseup", endPointerGesture, true);
    window.addEventListener("pointercancel", endPointerGesture, true);
    window.addEventListener("blur", endPointerGesture);
    window.addEventListener("pointermove", reconcilePointerGesture, true);
    document.documentElement.addEventListener("pointerleave", reconcilePointerGesture);
    window.addEventListener("lostpointercapture", endPointerGesture, true);
    window.addEventListener("focus", reconcileBrowserOverlayState);
    return () => {
      window.removeEventListener("misty:pointer-reorder", reorder);
      setBrowserWebviewsSuspended(false, "pointer-reorder");
      window.removeEventListener("pointerdown", beginPointerGesture, true);
      window.removeEventListener("pointerup", endPointerGesture, true);
      window.removeEventListener("mouseup", endPointerGesture, true);
      window.removeEventListener("pointercancel", endPointerGesture, true);
      window.removeEventListener("blur", endPointerGesture);
      window.removeEventListener("pointermove", reconcilePointerGesture, true);
      document.documentElement.removeEventListener("pointerleave", reconcilePointerGesture);
      window.removeEventListener("lostpointercapture", endPointerGesture, true);
      window.removeEventListener("focus", reconcileBrowserOverlayState);
      setBrowserPointerGestureActive(false);
    };
  }, []);
}

const overlayMutationAttributes = [
  "data-state",
  "data-browser-page-presented",
  "data-tab-kept",
  "hidden",
  "data-floating",
  "data-browser-overlay",
];

function isRelevantMutation(record: MutationRecord): boolean {
  if (record.target === document.body) return true;
  if (record.type === "attributes") return true;
  if (typeof isOverlayRelevantNode !== "function") return true;
  for (const node of record.addedNodes) {
    if (isOverlayRelevantNode(node)) return true;
  }
  for (const node of record.removedNodes) {
    if (isOverlayRelevantNode(node)) return true;
  }
  return false;
}

export function useBrowserOverlaySuspension(): void {
  useEffect(() => {
    const reason = "dom-overlay";
    let frame = 0;
    let lastOpen: boolean | undefined;
    let lastNotice: boolean | undefined;
    let lastPagePresented = document.documentElement.hasAttribute("data-browser-page-presented");
    const observedElements = new Set<Element>();
    const observedPoppers = new Set<Element>();

    const syncObservedGeometry = () => {
      const tracked =
        typeof collectTrackedOverlayElements === "function"
          ? collectTrackedOverlayElements(document)
          : [];
      if (geometryObserver) {
        const next = new Set(tracked);
        for (const el of observedElements) {
          if (!next.has(el)) {
            geometryObserver.unobserve(el);
            observedElements.delete(el);
          }
        }
        for (const el of next) {
          if (!observedElements.has(el)) {
            geometryObserver.observe(el);
            observedElements.add(el);
          }
        }
      }
      // Track `style` mutations only on mounted popper/overlay wrappers (typically 0-3 nodes),
      // avoiding subtree `style` mutation traffic during chat scrolling or animations.
      let poppersChanged = false;
      const nextPoppers = new Set<Element>();
      for (const el of tracked) {
        if (
          el.hasAttribute("data-radix-popper-content-wrapper") ||
          el.hasAttribute("data-browser-overlay")
        ) {
          nextPoppers.add(el);
          if (!observedPoppers.has(el)) poppersChanged = true;
        }
      }
      if (nextPoppers.size !== observedPoppers.size) poppersChanged = true;
      if (poppersChanged) {
        popperStyleObserver.disconnect();
        observedPoppers.clear();
        for (const el of nextPoppers) {
          popperStyleObserver.observe(el, { attributes: true, attributeFilter: ["style"] });
          observedPoppers.add(el);
        }
      }
    };

    const synchronize = () => {
      frame = 0;
      const pagePresented = document.documentElement.hasAttribute("data-browser-page-presented");
      if (pagePresented) {
        syncBrowserBackdrop();
      }
      syncObservedGeometry();
      const open = browserBlockingOverlayOpen();
      if (open !== lastOpen) {
        lastOpen = open;
        setBrowserWebviewsSuspended(open, reason);
      }
      const notice = browserNoticeShown();
      if (notice !== lastNotice) {
        lastNotice = notice;
        setBrowserWebviewsSuspended(notice, "browser-notice");
      }
      const anySuspended = open || notice || Boolean(hasBrowserWebviewSuspensions?.());
      if (pagePresented && !lastPagePresented && anySuspended) {
        reconcileBrowserOverlayState();
      }
      lastPagePresented = pagePresented;
    };
    const schedule = () => {
      if (frame) return;
      frame = window.requestAnimationFrame(synchronize);
    };
    const geometryObserver =
      typeof ResizeObserver === "function" ? new ResizeObserver(schedule) : null;
    const popperStyleObserver = new MutationObserver(schedule);

    const changed = (records: MutationRecord[]) => {
      let relevant = false;
      let immediate = false;
      for (const record of records) {
        if (!isRelevantMutation(record)) continue;
        relevant = true;
        if (record.target === document.body || record.type === "attributes") {
          immediate = true;
        }
      }
      if (!relevant) return;
      if (immediate) {
        const open = browserBlockingOverlayOpen();
        if (open && lastOpen !== true) {
          lastOpen = true;
          setBrowserWebviewsSuspended(true, reason);
        }
      }
      schedule();
    };

    const onSettledMotion = (event: Event) => {
      if (
        event.target instanceof Node &&
        (typeof isOverlayRelevantNode !== "function" || isOverlayRelevantNode(event.target))
      ) {
        schedule();
      }
    };

    const observer = new MutationObserver(changed);
    observer.observe(document.body, {
      attributes: true,
      attributeFilter: overlayMutationAttributes,
      childList: true,
      subtree: true,
    });
    window.addEventListener("resize", schedule);
    window.addEventListener("misty:workspace-geometry-changed", schedule);
    document.addEventListener("transitionend", onSettledMotion, true);
    document.addEventListener("animationend", onSettledMotion, true);
    synchronize();
    reconcileBrowserOverlayState();
    return () => {
      if (frame) window.cancelAnimationFrame(frame);
      observer.disconnect();
      popperStyleObserver.disconnect();
      observedPoppers.clear();
      geometryObserver?.disconnect();
      observedElements.clear();
      window.removeEventListener("resize", schedule);
      window.removeEventListener("misty:workspace-geometry-changed", schedule);
      document.removeEventListener("transitionend", onSettledMotion, true);
      document.removeEventListener("animationend", onSettledMotion, true);
      setBrowserWebviewsSuspended(false, reason);
      setBrowserWebviewsSuspended(false, "browser-notice");
    };
  }, []);
}
