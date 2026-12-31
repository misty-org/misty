import { useLayoutEffect, type RefObject } from "react";
import { remCss, uiPx } from "@misty-ui/desktop";
import { dockingMetrics } from "@/desktop/shell/DesktopLayout/panes/dockingGeometry";

export function windowChromeInsets(
  bounds: { left: number; right: number; top: number; bottom: number },
  width: number,
  left: number,
  right: number,
) {
  const touchesTitlebar = bounds.top < uiPx(dockingMetrics.titlebar) && bounds.bottom > 0;
  const clearance = uiPx(8);
  return {
    touchesTitlebar,
    left: touchesTitlebar ? Math.max(0, left + clearance - bounds.left) : 0,
    right:
      touchesTitlebar && right > 0 ? Math.max(0, bounds.right - (width - right - clearance)) : 0,
  };
}

export function useMergedTitlebar(
  ref: RefObject<HTMLElement | null>,
  layoutKey: string,
  enabled: boolean,
  chromeLeft: number,
  chromeRight: number,
  lightsInDrawer = false,
) {
  useLayoutEffect(() => {
    const shell = ref.current;
    if (!shell || !enabled) return;
    let frame = 0;
    const modified = new Map<HTMLElement, { drag: string | null }>();
    const basePadding = new WeakMap<HTMLElement, { left: string; right: string }>();
    const clear = (element: HTMLElement) => {
      const original = modified.get(element);
      element.removeAttribute("data-window-chrome");
      element.removeAttribute("data-window-titlebar-fallback-active");
      for (const property of ["left", "right", "top"])
        element.style.removeProperty(`--window-chrome-${property}`);
      element.style.removeProperty("--window-toolbar-base-left");
      element.style.removeProperty("--window-toolbar-base-right");
      if (original?.drag == null) element.removeAttribute("data-misty-window-titlebar-region");
      else element.setAttribute("data-misty-window-titlebar-region", original.drag);
      modified.delete(element);
    };
    const measure = () => {
      frame = 0;
      const shellBounds = shell.getBoundingClientRect();
      const scale = shell.offsetWidth ? shellBounds.width / shell.offsetWidth : 1;
      if (!scale) return;
      const bounds = (element: HTMLElement) => {
        const r = element.getBoundingClientRect();
        return {
          left: (r.left - shellBounds.left) / scale,
          right: (r.right - shellBounds.left) / scale,
          top: (r.top - shellBounds.top) / scale,
          bottom: (r.bottom - shellBounds.top) / scale,
        };
      };
      for (const element of modified.keys())
        element.removeAttribute("data-window-titlebar-fallback-active");
      const retained = new Set<HTMLElement>();
      const apply = (element: HTMLElement, fallback = false, sideTabs = false) => {
        const rect = bounds(element);
        if (
          rect.right <= rect.left ||
          rect.bottom <= rect.top ||
          element.closest('[inert], [aria-hidden="true"]')
        ) {
          if (modified.has(element) && element.closest('[inert], [aria-hidden="true"]'))
            retained.add(element);
          return;
        }
        const holder = sideTabs ? element.closest<HTMLElement>(".misty-sidebar-drawer") : null;
        const insets = windowChromeInsets(
          holder ? { ...rect, left: bounds(holder).left, right: bounds(holder).right } : rect,
          shellBounds.width / scale,
          chromeLeft,
          chromeRight,
        );
        if (!insets.touchesTitlebar) return;
        if (lightsInDrawer && element.dataset.windowToolbar === "beside-drawer") insets.left = 0;
        retained.add(element);
        if (!modified.has(element)) {
          modified.set(element, {
            drag: element.getAttribute("data-misty-window-titlebar-region"),
          });
          const style = getComputedStyle(element);
          basePadding.set(element, { left: style.paddingLeft, right: style.paddingRight });
        }
        if (insets.left > 0 || insets.right > 0 || sideTabs || fallback)
          element.dataset.windowChrome = "true";
        else delete element.dataset.windowChrome;
        const padding = basePadding.get(element)!;
        element.style.setProperty("--window-toolbar-base-left", padding.left);
        element.style.setProperty("--window-toolbar-base-right", padding.right);
        element.style.setProperty("--window-chrome-left", `${insets.left}px`);
        element.style.setProperty("--window-chrome-right", `${insets.right}px`);
        if (sideTabs)
          element.style.setProperty(
            "--window-chrome-top",
            insets.left || insets.right ? remCss(dockingMetrics.titlebar) : "0px",
          );
        else if (fallback) element.dataset.windowTitlebarFallbackActive = "true";
        else element.dataset.mistyWindowTitlebarRegion = "true";
      };
      shell
        .querySelectorAll<HTMLElement>("[data-window-toolbar]")
        .forEach((element) => apply(element));
      shell
        .querySelectorAll<HTMLElement>(".misty-workspace-tabs")
        .forEach((element) => apply(element, false, true));
      const sideTabs = shell.querySelector(".misty-workspace-tabs");
      if (!sideTabs)
        shell.querySelectorAll<HTMLElement>("[data-workspace-pane]").forEach((pane) => {
          if (![...retained].some((element) => pane.contains(element))) apply(pane, true);
        });
      for (const element of modified.keys()) if (!retained.has(element)) clear(element);
    };
    const schedule = () => {
      if (!frame) frame = requestAnimationFrame(measure);
    };
    const chromeParts = "[data-window-toolbar], [data-workspace-pane], .misty-workspace-tabs";
    const resize = new ResizeObserver(schedule);
    const observe = () => {
      resize.disconnect();
      resize.observe(shell);
      shell
        .querySelectorAll(`${chromeParts}, .misty-sidebar-drawer`)
        .forEach((element) => resize.observe(element));
    };
    const ignoredTags = new Set([
      "SPAN",
      "CODE",
      "P",
      "A",
      "STRONG",
      "EM",
      "LI",
      "TR",
      "TD",
      "TH",
      "SVG",
      "PATH",
      "BR",
      "TEXTAREA",
      "INPUT",
      "PRE",
    ]);
    const nonChromeSubtree =
      ".agent-transcript, [data-slot='message-composer'], [data-slot='bot-conversation-stream'], [data-slot='workspace-agent-chat-stream'], .xterm, .cm-editor, .ProseMirror";
    const holdsChrome = (node: Node) => {
      if (!(node instanceof Element)) return false;
      if (node.matches(chromeParts)) return true;
      if (ignoredTags.has(node.tagName)) return false;
      return node.querySelector(chromeParts) !== null;
    };
    const mutations = new MutationObserver((records) => {
      let needsObserve = false;
      let needsSchedule = false;
      for (const record of records) {
        if (record.type === "childList") {
          if (record.target instanceof Element && record.target.closest(nonChromeSubtree)) continue;
          let hit = false;
          for (const node of record.addedNodes) {
            if (holdsChrome(node)) {
              hit = true;
              break;
            }
          }
          if (!hit) {
            for (const node of record.removedNodes) {
              if (holdsChrome(node)) {
                hit = true;
                break;
              }
            }
          }
          if (hit) {
            needsObserve = true;
            needsSchedule = true;
            break;
          }
        } else if (
          record.type === "attributes" &&
          record.target instanceof Element &&
          (record.target.matches(chromeParts) ||
            record.target.matches("[data-workspace-tab-panel], .misty-sidebar-drawer"))
        ) {
          needsSchedule = true;
        }
      }
      if (needsObserve) observe();
      if (needsSchedule) schedule();
    });
    mutations.observe(shell, {
      subtree: true,
      childList: true,
      attributes: true,
      attributeFilter: ["aria-hidden", "inert"],
    });
    window.addEventListener("resize", schedule);
    observe();
    measure();
    return () => {
      cancelAnimationFrame(frame);
      resize.disconnect();
      mutations.disconnect();
      window.removeEventListener("resize", schedule);
      for (const element of modified.keys()) clear(element);
    };
  }, [ref, layoutKey, enabled, chromeLeft, chromeRight, lightsInDrawer]);
}
