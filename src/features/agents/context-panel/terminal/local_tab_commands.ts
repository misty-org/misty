// Orca uses the floating terminal's tab set while that panel owns focus.
// Resolve current plain-shell tabs at dispatch. Never address a PTY or send
// input to a CLI, Herdr, or a paired computer from a navigation command.
import type { RefObject } from "react";
import { useWorkspaceViewFocused } from "@/features/app-windows";
import { useShortcutHandler } from "@/features/shortcuts";
import { getNextTerminalCycleTab } from "@/shared/lib/terminal_tab_cycle";
import { useTerminalStore } from "./terminal_store";

export function useLocalTabCommands(
  host: RefObject<HTMLElement | null> | null,
  chat: string,
  active: string,
  rename: (id: string) => void,
  select: (id: string) => void,
) {
  const focused = useWorkspaceViewFocused();
  function context() {
    const node = host?.current;
    if (!node?.isConnected || node.closest("[hidden],[inert],[data-tab-kept]")) return;
    const floating = node.closest("[data-floating-terminal-panel]");
    if (
      floating
        ? !floating.contains(document.activeElement)
        : !focused || document.activeElement?.closest("[data-floating-terminal-panel]")
    )
      return;
    const state = useTerminalStore.getState();
    const tabs = state.tabsByChat[chat] ?? [];
    const current = tabs.find((tab) => tab.id === state.activeByChat[chat]) ?? tabs.at(-1);
    if (!current || current.id !== active) return;
    return tabs;
  }
  function next(direction: 1 | -1) {
    const tabs = context();
    if (!tabs?.length) return;
    return getNextTerminalCycleTab(
      tabs.map(({ id }) => ({ type: "terminal", id, tabId: id })),
      { type: "terminal", id: active, tabId: active },
      direction,
    );
  }
  function move(direction: 1 | -1) {
    const tab = next(direction);
    if (!tab) return false;
    select(tab.tabId);
  }
  useShortcutHandler(
    "workspace.rename_tab",
    () => rename(active),
    () => !!context(),
    100,
  );
  useShortcutHandler(
    "workspace.next_terminal_tab",
    () => move(1),
    () => !!next(1),
    100,
  );
  useShortcutHandler(
    "workspace.previous_terminal_tab",
    () => move(-1),
    () => !!next(-1),
    100,
  );
}
