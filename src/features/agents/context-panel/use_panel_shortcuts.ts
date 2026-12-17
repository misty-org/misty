// T3 Code useRightPanelActions.ts, useChatShortcuts.ts and RightPanelTabs.tsx.
// Copyright (c) 2026 T3 Tools Inc. MIT, revision 3230a8a3, see NOTICE.
import type { RefObject } from "react";
import { useShortcutHandler } from "@/features/shortcuts";
import { sidePanelShown, sidePanelWidened, useSidePanel } from "./side_panel_store";

type PanelMenu = { open(): void; closeActive(): boolean };
const menus = new WeakMap<HTMLButtonElement, PanelMenu>();
const blocked =
  "[data-tab-kept],[hidden],[inert],[aria-hidden=true],[data-browser-shortcuts],[data-herdr-stage],[data-terminal-pane],.xterm,.cm-editor,[data-private-editor]";
const layers =
  "[data-misty-dictating],[role=dialog]:not([data-state=closed]),[role=alertdialog],[role=menu],[data-misty-layer-portal]:not([data-state=closed]),[aria-modal=true]:not([data-state=closed])";

export function registerPanelMenu(trigger: HTMLButtonElement, actions: PanelMenu) {
  menus.set(trigger, actions);
  return () => {
    if (menus.get(trigger) === actions) menus.delete(trigger);
  };
}

function panelMenu(frame: HTMLElement) {
  const triggers = frame.querySelectorAll<HTMLButtonElement>("[data-chat-pane-menu]");
  return Array.from(triggers).find(
    (node) =>
      !node.disabled && !node.closest(blocked) && node.getClientRects().length && menus.has(node),
  );
}

function transferFocus(frame: HTMLElement, opening: boolean) {
  const previous = document.activeElement;
  requestAnimationFrame(() => {
    if (
      !frame.isConnected ||
      frame.closest(blocked) ||
      document.querySelector(layers) ||
      (document.activeElement !== previous && document.activeElement !== document.body)
    )
      return;
    const current = sidePanelShown(useSidePanel.getState());
    if (opening !== current) return;
    const target = opening
      ? panelMenu(frame)
      : frame.querySelector<HTMLTextAreaElement>(
          "[data-slot=message-composer] textarea:not(:disabled)",
        );
    if (target && !target.closest(blocked) && target.getClientRects().length)
      target.focus({ preventScroll: true });
  });
}

export function usePanelShortcuts(
  ref: RefObject<HTMLElement | null>,
  active: boolean,
  browserSplit?: () => void,
) {
  function focused() {
    const frame = ref.current;
    const field = document.activeElement;
    return active &&
      frame?.isConnected &&
      frame.getClientRects().length &&
      field instanceof HTMLElement &&
      frame.contains(field) &&
      !field.closest(blocked) &&
      !document.querySelector(layers)
      ? frame
      : undefined;
  }
  const available = () => !!focused();
  const handle =
    (action: (frame: HTMLElement) => boolean) =>
    ({ event }: { event: KeyboardEvent }) => {
      const frame = focused();
      if (
        !frame ||
        event.repeat ||
        event.isComposing ||
        event.keyCode === 229 ||
        event.target !== document.activeElement
      )
        return false;
      return action(frame);
    };
  useShortcutHandler(
    "rightPanel.toggle",
    handle((frame) => {
      const state = useSidePanel.getState();
      const opening = !sidePanelShown(state);
      state.togglePanel();
      transferFocus(frame, opening);
      return true;
    }),
    available,
  );
  useShortcutHandler(
    "rightPanel.toggleMaximized",
    handle((frame) => {
      const state = useSidePanel.getState();
      if (!state.panes.length) return false;
      const opening = !sidePanelShown(state);
      if (opening) state.togglePanel();
      if (!opening || !sidePanelWidened(state)) state.toggleWidened();
      transferFocus(frame, opening || !sidePanelWidened(state));
      return true;
    }),
    available,
  );
  useShortcutHandler(
    "tab.newBrowserSplitRight",
    handle(() => {
      if (!browserSplit) return false;
      browserSplit();
      return true;
    }),
    () => Boolean(browserSplit) && available(),
  );
  const menu = (open: boolean) =>
    handle((frame) => {
      if (!sidePanelShown(useSidePanel.getState())) return false;
      const trigger = panelMenu(frame);
      const menu = trigger && menus.get(trigger);
      if (!trigger || !menu) return false;
      if (!open) return menu.closeActive();
      trigger.focus({ preventScroll: true });
      menu.open();
      return true;
    });
  useShortcutHandler("rightPanel.new", menu(true), available);
  useShortcutHandler("rightPanel.close", menu(false), available);
}
