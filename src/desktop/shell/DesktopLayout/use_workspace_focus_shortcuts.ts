// Adapted from T3 Code apps/web/src/lib/workspaceFocus.ts and AppSidebarLayout.tsx
// (3230a8a3, Copyright (c) 2026 T3 Tools Inc., MIT, see NOTICE).
import { useEffect, useRef } from "react";
import { useShortcutHandler } from "@/features/shortcuts";

const areaSelector =
  "[data-sidebar-panel],[data-workspace-pane],[data-workspace-side-panel],[data-slot=message-composer]";
const boundary =
  "[role=dialog],[role=alertdialog],[role=menu],[role=listbox],[data-misty-layer-portal],dialog[open]";
const excluded =
  "[hidden],[aria-hidden=true],[inert],[data-tab-kept],[data-terminal-pane],[data-terminal-stage],.xterm,.cm-editor,[data-private-editor],[data-browser-shortcuts]";
const preferred =
  "[aria-current=page],[data-workspace-thread-list] input,[data-slot=message-composer-text] textarea,textarea[data-slot=message-composer-text]";
const focusable = "button,a[href],input,textarea,select,[contenteditable=true],[tabindex]";

function visible(element: HTMLElement) {
  if (
    !element.isConnected ||
    element.closest(excluded) ||
    element.matches(":disabled,[aria-disabled=true]")
  )
    return false;
  const style = getComputedStyle(element);
  return (
    style.display !== "none" &&
    style.visibility !== "hidden" &&
    Array.from(element.getClientRects()).some((rect) => rect.width > 0 && rect.height > 0)
  );
}

type Remembered = WeakMap<HTMLElement, HTMLElement>;
function focusArea(area: HTMLElement, last: Remembered) {
  const belongs = (item: HTMLElement) =>
    item.closest(areaSelector) === area &&
    item.tabIndex >= 0 &&
    !item.closest(boundary) &&
    visible(item);
  const targets = new Set<HTMLElement>();
  const previous = last.get(area);
  if (previous && belongs(previous)) targets.add(previous);
  const first = Array.from(area.querySelectorAll<HTMLElement>(preferred)).find(belongs);
  if (first) targets.add(first);
  const fallback = Array.from(area.querySelectorAll<HTMLElement>(focusable)).find(belongs);
  if (fallback) targets.add(fallback);
  if (area.tabIndex >= 0) targets.add(area);
  for (const item of targets) {
    item.focus({ preventScroll: true });
    if (document.activeElement === item) {
      item.scrollIntoView?.({ block: "nearest", inline: "nearest" });
      return true;
    }
  }
  return false;
}

function moveWorkspaceFocus(event: KeyboardEvent, direction: 1 | -1, last: Remembered) {
  const frame = document.querySelector<HTMLElement>("[data-misty-desktop-frame]");
  const target = document.activeElement;
  if (
    !frame ||
    event.isComposing ||
    event.keyCode === 229 ||
    target?.closest(boundary + "," + excluded) ||
    (target && target !== document.body && !frame.contains(target)) ||
    document.querySelector("[aria-modal=true]:not([data-state=closed]),dialog[open]")
  )
    return false;
  const areas = Array.from(frame.querySelectorAll<HTMLElement>(areaSelector))
    .filter((area) => visible(area) && !area.closest(boundary))
    .sort(
      (a, b) =>
        Number(b.matches("[data-sidebar-panel]")) - Number(a.matches("[data-sidebar-panel]")),
    );
  if (!areas.length) return false;
  const current = target?.closest<HTMLElement>(areaSelector);
  const index = current ? areas.indexOf(current) : -1;
  const start = index === -1 ? (direction === 1 ? -1 : 0) : index;
  for (let distance = 1; distance <= areas.length; distance++) {
    const next = areas[(start + direction * distance + areas.length) % areas.length];
    if (next !== current && focusArea(next, last)) return true;
  }
  return false;
}

/** Keep a last focused control per mounted area, without retaining closed tabs. */
export function useWorkspaceFocusShortcuts(enabled: boolean) {
  const history = useRef<Remembered>(new WeakMap());
  useEffect(() => {
    if (!enabled) return;
    const remember = (event: FocusEvent) => {
      const element = event.target;
      if (!(element instanceof HTMLElement) || element.closest(boundary + "," + excluded)) return;
      const area = element.closest<HTMLElement>(areaSelector);
      if (area && area !== element) history.current.set(area, element);
    };
    document.addEventListener("focusin", remember);
    return () => {
      document.removeEventListener("focusin", remember);
      history.current = new WeakMap();
    };
  }, [enabled]);
  useShortcutHandler(
    "workspace.focusNext",
    ({ event }) => moveWorkspaceFocus(event, 1, history.current),
    enabled,
  );
  useShortcutHandler(
    "workspace.focusPrevious",
    ({ event }) => moveWorkspaceFocus(event, -1, history.current),
    enabled,
  );
}
