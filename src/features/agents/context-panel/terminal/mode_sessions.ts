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
  splitRatio,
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
