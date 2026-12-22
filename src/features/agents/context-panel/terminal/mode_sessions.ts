import { clearTerminalSessionState } from "./sessions";
import { terminalAPI, TERMINAL_GONE, type KeptTerminal } from "./terminal_api";
import {
  terminalPanes,
  useTerminalStore,
  type TerminalPane,
  type TerminalTab,
} from "./terminal_store";
import {
  closePane,
  paneIds,
  singlePane,
  splitPane,
  splitRatio,
  type Direction,
  type Tile,
  type TileLayout,
} from "./tile_layout";

export const modeIdPrefix = "mode-terminal-";
export const scratchTerminalLabel = "Misty terminal";
export function isSharedHostTerminalId(id: string): boolean {
  if (id.startsWith("tui-")) return false;
  return id.startsWith(modeIdPrefix) || id.startsWith("workspace-");
}
/** Empty is a private host marker. It must never be interpreted as cwd. */
export const newModePaneId = (folder: string) =>
  modeIdPrefix + (folder === "" ? "scratch-" : "") + crypto.randomUUID();
export const layoutFor = (tab: TerminalTab) => tab.layout ?? singlePane(tab.id);

export function editLayout(chat: string, tabId: string, edit: (current: TileLayout) => TileLayout) {
  useTerminalStore.setState((state) => {
    const tabs = state.tabsByChat[chat] ?? [];
    const tab = tabs.find((entry) => entry.id === tabId);
    if (!tab) return state;
    const current = layoutFor(tab);
    const next = edit(current);
    if (
      current === next ||
      (current.root === next.root && current.focus === next.focus && current.zoomed === next.zoomed)
    )
      return state;
    return {
      tabsByChat: {
        ...state.tabsByChat,
        [chat]: tabs.map((entry) => (entry === tab ? { ...entry, layout: next } : entry)),
      },
    };
  });
}

// As in Herdr's Tab::split, a failed spawn leaves topology and focus intact.
// If the target disappeared while the shell started, keep that shell as a tab.
export function addSplit(
  chat: string,
  tabId: string,
  target: string,
  pane: TerminalPane,
  direction: Direction,
) {
  const state = useTerminalStore.getState();
  const tabs = state.tabsByChat[chat] ?? [];
  const tab = tabs.find((entry) => entry.id === tabId);
  const current = tab && layoutFor(tab);
  const layout = current && splitPane(current, target, pane.id, direction);
  if (!tab || !layout || layout === current) {
    state.reopenTab(chat, pane.id, pane.folder);
    return;
  }
  const next = { ...tab, panes: [...terminalPanes(tab), pane], layout };
  useTerminalStore.setState({
    tabsByChat: {
      ...state.tabsByChat,
      [chat]: tabs.map((entry) => (entry === tab ? next : entry)),
    },
  });
}

export async function endModePane(chat: string, tabId: string, id: string) {
  const tab = useTerminalStore.getState().tabsByChat[chat]?.find((entry) => entry.id === tabId);
  if (!tab || !terminalPanes(tab).some((pane) => pane.id === id)) return;
  try {
    await terminalAPI.close(id);
  } catch (error) {
    if ((error instanceof Error ? error.message : String(error)) !== TERMINAL_GONE) throw error;
  }
  clearTerminalSessionState(id);
  useTerminalStore.setState((state) => {
    const tabs = state.tabsByChat[chat] ?? [];
    const index = tabs.findIndex((entry) => entry.id === tabId);
    const closing = tabs[index];
    if (!closing) return state;
    const layout = closePane(layoutFor(closing), id);
    const next = [...tabs];
    if (layout) {
      next[index] = {
        ...closing,
        layout,
        panes: terminalPanes(closing).filter((p) => p.id !== id),
      };
    } else {
      next.splice(index, 1);
    }
    const active =
      !layout && state.activeByChat[chat] === tabId
        ? next[Math.min(index, next.length - 1)]?.id
        : state.activeByChat[chat];
    return {
      tabsByChat: { ...state.tabsByChat, [chat]: next },
      activeByChat: { ...state.activeByChat, [chat]: active ?? "" },
    };
  });
}

// Store only pane ids and split geometry in this webview. Folder paths, user
// labels and permission decisions must always come from the native registry.
export function rememberLayout(chat: string, tabs: TerminalTab[], active?: string) {
  try {
    if (tabs.length === 0) sessionStorage.removeItem(chat);
    else
      sessionStorage.setItem(
        chat,
        JSON.stringify({
          layouts: tabs.map(layoutFor),
          active: tabs.findIndex((t) => t.id === active),
        }),
      );
  } catch {
    /* Storage is optional. The running PTYs remain attached. */
  }
}

function restoreNode(node: Tile, live: Map<string, TerminalPane>, depth = 0): Tile | null {
  if (!node || typeof node !== "object" || depth > 64) return null;
  if ("id" in node) return live.delete(node.id) ? { id: node.id } : null;
  if (node.direction !== "horizontal" && node.direction !== "vertical") return null;
  const first = restoreNode(node.first, live, depth + 1);
  const second = restoreNode(node.second, live, depth + 1);
  if (!first || !second) return first ?? second;
  return { direction: node.direction, ratio: splitRatio(node.ratio), first, second };
}

export function recoverModeTabs(chat: string, kept: KeptTerminal[]) {
  const state = useTerminalStore.getState();
  if (state.tabsByChat[chat]) return;
  const live = new Map<string, TerminalPane>();
  for (const { id, folder, running } of kept) {
    if (running && isSharedHostTerminalId(id)) live.set(id, { id, folder });
  }
  const pending = new Map(live);
  const tabs: TerminalTab[] = [];
  let active: string | undefined;
  try {
    const saved = JSON.parse(sessionStorage.getItem(chat) ?? "null") as {
      layouts: TileLayout[];
      active: number;
    } | null;
    if (Array.isArray(saved?.layouts)) {
      saved.layouts.forEach((layout, index) => {
        const root = restoreNode(layout?.root, pending);
        if (!root) return;
        const ids = paneIds(root);
        const panes = ids.map((id) => live.get(id)!);
        const first = panes[0]!;
        if (index === saved.active) active = first.id;
        const focus = ids.includes(layout.focus) ? layout.focus : first.id;
        const previous =
          layout.previous && ids.includes(layout.previous) ? layout.previous : undefined;
        tabs.push(
          panes.length === 1
            ? first
            : {
                ...first,
                panes,
                layout: { root, focus, previous, zoomed: layout.zoomed === true },
              },
        );
      });
    }
  } catch {
    /* Ignore unreadable renderer hints. Never restore untracked sessions. */
  }
  tabs.push(...pending.values());
  if (!tabs.length) return;
  useTerminalStore.setState({
    tabsByChat: { ...state.tabsByChat, [chat]: tabs },
    activeByChat: { ...state.activeByChat, [chat]: active ?? tabs[0]!.id },
  });
}

export function syncLiveModeTabs(chat: string, kept: KeptTerminal[]) {
  const state = useTerminalStore.getState();
  const existing = state.tabsByChat[chat];
  if (!existing) {
    recoverModeTabs(chat, kept);
    return;
  }
  const live = new Map<string, { pane: TerminalPane; title?: string }>();
  for (const { id, folder, title, running } of kept) {
    if (running && isSharedHostTerminalId(id) && !live.has(id)) {
      live.set(id, { pane: { id, folder }, title: title ?? undefined });
    }
  }
  const seen = new Set<string>();
  const next: TerminalTab[] = [];
  let changed = false;

  for (const tab of existing) {
    const panes = terminalPanes(tab);
    const deadIds = panes.filter((pane) => !live.has(pane.id)).map((pane) => pane.id);
    if (deadIds.length === 0) {
      for (const pane of panes) seen.add(pane.id);
      next.push(tab);
      continue;
    }
    changed = true;
    let layout: TileLayout | null = layoutFor(tab);
    for (const deadId of deadIds) {
      layout = layout ? closePane(layout, deadId) : null;
    }
    if (!layout) continue;
    const alivePanes = panes.filter((pane) => live.has(pane.id));
    for (const pane of alivePanes) seen.add(pane.id);
    const first = alivePanes[0];
    if (!first) continue;
    next.push(
      alivePanes.length === 1
        ? { ...tab, id: first.id, folder: first.folder, panes: undefined, layout: undefined }
        : { ...tab, id: first.id, folder: first.folder, panes: alivePanes, layout },
    );
  }

  for (const [id, entry] of live) {
    if (seen.has(id)) continue;
    changed = true;
    next.push(entry.title ? { ...entry.pane, title: entry.title } : entry.pane);
  }

  if (!changed) return;
  const currentActive = state.activeByChat[chat];
  const active =
    currentActive && next.some((tab) => tab.id === currentActive)
      ? currentActive
      : (next[0]?.id ?? "");
  useTerminalStore.setState({
    tabsByChat: { ...state.tabsByChat, [chat]: next },
    activeByChat: { ...state.activeByChat, [chat]: active },
  });
}

// Herdr's move-tab action moves the whole tab and leaves its focused pane
// intact. The regular layout snapshot restores this order after a reload.
export function reorderModeTab(chat: string, id: string, index: number) {
  useTerminalStore.setState((state) => {
    const tabs = state.tabsByChat[chat];
    if (!tabs || !Number.isInteger(index) || index < 0 || index >= tabs.length) return state;
    const from = tabs.findIndex((tab) => tab.id === id);
    if (from < 0 || from === index) return state;
    const next = [...tabs];
    next.splice(from, 1);
    next.splice(index, 0, tabs[from]!);
    // Retain the implicit last tab when the visible selection was not saved.
    const active = tabs.find((t) => t.id === state.activeByChat[chat]) ?? tabs.at(-1)!;
    return {
      tabsByChat: { ...state.tabsByChat, [chat]: next },
      activeByChat: { ...state.activeByChat, [chat]: active.id },
    };
  });
}
