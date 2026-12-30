import { useEffect, useRef } from "react";
import { dockLeaves, useWorkspaceStore, useWorkspaceViewFocused } from "@/features/app-windows";
import { registerShortcutHandler, type ShortcutInvocation } from "@/features/shortcuts";
import type { TabsStore } from "@/features/file-manager/store/tabs_store";

/** Above the Browser, whose page stays loaded, and listening, while Files is the one on screen. */
const PRIORITY = 200;

const overlays =
  ":is([role='dialog'], [role='alertdialog'], [role='menu']):not([data-state='closed'])";

/** A command from the menu bar has no target, so where the keyboard is stands in for it. */
const inOverlay = ({ event }: ShortcutInvocation) => {
  const at = event.target instanceof Element ? event.target : document.activeElement;
  return Boolean(at?.closest(overlays));
};

/** Misty's own tab and pane shortcuts, answered by Files while it is the page in use. */
export function useTabShortcuts(tabs: TabsStore) {
  const focused = useWorkspaceViewFocused();
  const inUse = useRef(focused);
  inUse.current = focused;
  useEffect(() => {
    const { openTab, closeTab, closeOthers, reopenTab, stepTab } = tabs.getState();
    const windowPanes = () => dockLeaves(useWorkspaceStore.getState().layout.root).length;
    const once = (run: () => boolean | void) => (invocation: ShortcutInvocation) =>
      invocation.event.repeat || inOverlay(invocation) || run() !== false;
    const step = (direction: 1 | -1) => (invocation: ShortcutInvocation) => {
      if (!inOverlay(invocation)) stepTab(direction);
      return true;
    };
    const toSide = (index: number) =>
      once(() => {
        const { sides, active, switchSide } = tabs.getState();
        // At the edge, the shortcut goes on to the window's own panes.
        if (sides.length < 2 || sides[index].id === active) return false;
        switchSide();
      });
    const handlers: [string, (invocation: ShortcutInvocation) => boolean][] = [
      ["workspace.new_tab", once(() => openTab())],
      // With one tab left, the shortcut goes on to close the window's own pane, if it has another.
      ["workspace.close_tab", once(() => closeTab() || windowPanes() < 2)],
      ["workspace.reopen_tab", once(reopenTab)],
      ["workspace.clear_tabs", once(() => closeOthers())],
      ["workspace.next_tab", step(1)],
      ["workspace.previous_tab", step(-1)],
      ["workspace.focus_pane_left", toSide(0)],
      ["workspace.focus_pane_right", toSide(1)],
    ];
    const stops = handlers.map(([id, run]) =>
      registerShortcutHandler(id, run, () => inUse.current, PRIORITY),
    );
    return () => stops.forEach((stop) => stop());
  }, [tabs]);
}
