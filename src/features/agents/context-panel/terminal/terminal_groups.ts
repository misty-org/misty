// Adapted from T3's lib/cycleThreadTerminal.ts and terminalUiStateStore.ts
// (MIT, Copyright (c) 2026 T3 Tools Inc.). A chat's groups are terminal tabs.
// Shells can have a nested tree, whose visible order can differ from creation.
import { focusPane, paneIds } from "./tile_layout";
import { terminalPanes, useTerminalStore, type TerminalTab } from "./terminal_store";

export function activePaneId(tab: TerminalTab) {
  const id = tab.layout?.focus ?? tab.activePaneId;
  const panes = terminalPanes(tab);
  return panes.find((pane) => pane.id === id)?.id ?? panes[0]!.id;
}

export function activatePane(chat: string, tabId: string, paneId: string) {
  useTerminalStore.setState((state) => {
    const tabs = state.tabsByChat[chat] ?? [];
    const tab = tabs.find((t) => t.id === tabId);
    if (!tab || !terminalPanes(tab).some((p) => p.id === paneId)) return state;
    if (tab.layout && !paneIds(tab.layout.root).includes(paneId)) return state;
    const selected = state.activeByChat[chat] === tabId;
    const focused = activePaneId(tab) === paneId;
    if (selected && focused) return state;
    const changed = tab.layout
      ? { ...tab, layout: focusPane(tab.layout, paneId) }
      : { ...tab, activePaneId: paneId };
    return {
      activeByChat: selected ? state.activeByChat : { ...state.activeByChat, [chat]: tabId },
      tabsByChat: focused
        ? state.tabsByChat
        : {
            ...state.tabsByChat,
            [chat]: tabs.map((t) => (t === tab ? changed : t)),
          },
    };
  });
}

export function cycleTerminal(chat: string, direction: -1 | 1) {
  const state = useTerminalStore.getState();
  const tabs = state.tabsByChat[chat] ?? [];
  const current = tabs.find((tab) => tab.id === state.activeByChat[chat]) ?? tabs.at(-1);
  if (!current) return;
  const panes = tabs.flatMap((tab) => {
    const ids = tab.layout ? paneIds(tab.layout.root) : terminalPanes(tab).map((pane) => pane.id);
    return ids.map((id) => ({ tab: tab.id, id }));
  });
  const active = activePaneId(current);
  const index = panes.findIndex((p) => p.id === active && p.tab === current.id);
  if (index < 0 || panes.length < 2) return;
  const next = panes[(index + direction + panes.length) % panes.length]!;
  activatePane(chat, next.tab, next.id);
}

// Sizes are percentages, not a source of terminal IDs or project access.
export function paneSizes(tab: TerminalTab, sizes = tab.paneSizes) {
  if (
    !Array.isArray(sizes) ||
    sizes.length !== tab.panes?.length ||
    sizes.length < 2 ||
    !sizes.every((size) => Number.isFinite(size) && size > 0 && size < 100) ||
    Math.abs(100 - sizes.reduce((sum, size) => sum + size, 0)) > 0.001
  )
    return;
  return sizes;
}

export function rememberPaneSizes(chat: string, tabId: string, sizes: number[]) {
  useTerminalStore.setState((state) => {
    const tabs = state.tabsByChat[chat] ?? [];
    const tab = tabs.find((t) => t.id === tabId);
    if (!tab || tab.layout || !paneSizes(tab, sizes)) return state;
    const before = paneSizes(tab);
    if (sizes.every((size, i) => Math.abs(size - (before?.[i] ?? 100 / sizes.length)) < 0.001)) {
      return state;
    }
    return {
      tabsByChat: {
        ...state.tabsByChat,
        [chat]: tabs.map((t) => (t === tab ? { ...tab, paneSizes: [...sizes] } : t)),
      },
    };
  });
}
