import { create } from "zustand";
import { clearTerminalSessionState } from "./sessions";
import { terminalAPI } from "./terminal_api";
import type { TileLayout } from "./tile_layout";

export interface TerminalPane {
  id: string;
  folder: string;
}

export interface TerminalTab {
  id: string;
  folder: string;
  title?: string;
  split?: "horizontal" | "vertical";
  activePaneId?: string;
  paneSizes?: number[];
  panes?: TerminalPane[];
  layout?: TileLayout;
}

export function terminalPanes(tab: TerminalTab): TerminalPane[] {
  return tab.panes?.length ? tab.panes : [{ id: tab.id, folder: tab.folder }];
}

interface TerminalState {
  tabsByChat: Record<string, TerminalTab[]>;
  activeByChat: Record<string, string>;
  newTab: (chat: string, folder: string, title?: string) => string;
  selectTab: (chat: string, id: string) => void;
  closeTab: (chat: string, id: string) => void;
  renameTab: (chat: string, id: string, title: string) => void;
  reopenTab: (chat: string, id: string, folder: string) => void;
  splitTab: (chat: string, tabId: string, direction: "horizontal" | "vertical") => string | null;
  closePane: (chat: string, tabId: string, paneId: string) => void;
}

export function terminalChatKey(conversationId: string, viewId: string | null): string {
  return conversationId || `new:${viewId ?? ""}`;
}

function destroySession(id: string): void {
  clearTerminalSessionState(id);
  void terminalAPI.close(id).catch(() => undefined);
}

const newId = () => `terminal-${crypto.randomUUID()}`;

const STORAGE_KEY = "misty.chatTerminalTabs";
const MODE_PREFIX = "mode-terminal:";
export const modeTerminalKey = (scope: string) => MODE_PREFIX + scope;
/** The folder a shell was opened with, which attaching to it has to name again. */
export const modeTerminalFolder = (scope: string, id: string) =>
  useTerminalStore.getState().tabsByChat[modeTerminalKey(scope)]?.find((tab) => tab.id === id)
    ?.folder;

// Shell mode only attaches within this window. Its paths and ids must never be
// restored from another renderer's shared chat storage.
const chatEntries = <T>(record: Record<string, T>) =>
  Object.fromEntries(Object.entries(record).filter(([key]) => !key.startsWith(MODE_PREFIX)));

function readSaved(): Pick<TerminalState, "tabsByChat" | "activeByChat"> {
  const empty = { tabsByChat: {}, activeByChat: {} };
  try {
    const raw = localStorage.getItem(STORAGE_KEY);
    if (!raw) return empty;
    const saved = JSON.parse(raw) as Partial<typeof empty>;
    return {
      tabsByChat: chatEntries(saved.tabsByChat ?? {}),
      activeByChat: chatEntries(saved.activeByChat ?? {}),
    };
  } catch {
    return empty;
  }
}

export const useTerminalStore = create<TerminalState>((set, get) => ({
  ...readSaved(),

  newTab: (chat, folder, title) => {
    const id = newId();
    const tab: TerminalTab = title ? { id, folder, title } : { id, folder };
    set((s) => ({
      tabsByChat: { ...s.tabsByChat, [chat]: [...(s.tabsByChat[chat] ?? []), tab] },
      activeByChat: { ...s.activeByChat, [chat]: id },
    }));
    return id;
  },

  selectTab: (chat, id) => set((s) => ({ activeByChat: { ...s.activeByChat, [chat]: id } })),

  closeTab: (chat, id) => {
    const closing = (get().tabsByChat[chat] ?? []).find((tab) => tab.id === id);
    if (!closing) return;
    for (const pane of terminalPanes(closing)) destroySession(pane.id);
    set((s) => {
      const tabs = (s.tabsByChat[chat] ?? []).filter((tab) => tab.id !== id);
      const closedIndex = (s.tabsByChat[chat] ?? []).findIndex((tab) => tab.id === id);
      const nextActive =
        s.activeByChat[chat] === id
          ? (tabs[Math.min(closedIndex, tabs.length - 1)]?.id ?? "")
          : s.activeByChat[chat];
      return {
        tabsByChat: { ...s.tabsByChat, [chat]: tabs },
        activeByChat: { ...s.activeByChat, [chat]: nextActive },
      };
    });
  },

  reopenTab: (chat, id, folder) => {
    if (terminalsInTabs(get().tabsByChat).has(id)) return;
    set((s) => ({
      tabsByChat: { ...s.tabsByChat, [chat]: [...(s.tabsByChat[chat] ?? []), { id, folder }] },
      activeByChat: { ...s.activeByChat, [chat]: id },
    }));
  },

  renameTab: (chat, id, title) =>
    set((s) => ({
      tabsByChat: {
        ...s.tabsByChat,
        [chat]: (s.tabsByChat[chat] ?? []).map((tab) =>
          tab.id === id ? { ...tab, title: title.trim() || undefined } : tab,
        ),
      },
    })),

  splitTab: (chat, tabId, direction) => {
    const existing = (get().tabsByChat[chat] ?? []).find((tab) => tab.id === tabId);
    if (!existing) return null;
    const paneId = newId();
    const currentPanes = terminalPanes(existing);
    const nextPanes = [...currentPanes, { id: paneId, folder: existing.folder }];
    set((s) => ({
      tabsByChat: {
        ...s.tabsByChat,
        [chat]: (s.tabsByChat[chat] ?? []).map((tab) =>
          tab.id === tabId
            ? {
                ...tab,
                split: direction,
                panes: nextPanes,
                activePaneId: paneId,
                paneSizes: undefined,
              }
            : tab,
        ),
      },
    }));
    return paneId;
  },

  closePane: (chat, tabId, paneId) => {
    const existing = (get().tabsByChat[chat] ?? []).find((tab) => tab.id === tabId);
    if (!existing) return;
    const currentPanes = terminalPanes(existing);
    if (!currentPanes.some((pane) => pane.id === paneId)) return;
    if (currentPanes.length <= 1) {
      get().closeTab(chat, tabId);
      return;
    }
    destroySession(paneId);
    const remaining = currentPanes.filter((pane) => pane.id !== paneId);
    const focused = existing.activePaneId ?? currentPanes[0]!.id;
    const index = currentPanes.findIndex((pane) => pane.id === paneId);
    const activePaneId = remaining.some((pane) => pane.id === focused)
      ? focused
      : remaining[Math.min(index, remaining.length - 1)]!.id;
    set((s) => ({
      tabsByChat: {
        ...s.tabsByChat,
        [chat]: (s.tabsByChat[chat] ?? []).map((tab) =>
          tab.id === tabId
            ? {
                ...tab,
                // The tab id can outlive its first shell. Keep the surviving pane's real id.
                panes: remaining,
                activePaneId,
                paneSizes: undefined,
                split: remaining.length > 1 ? tab.split : undefined,
              }
            : tab,
        ),
      },
    }));
  },
}));

let lastPersistedTerminalJson = "";
let terminalPersistTimer: ReturnType<typeof setTimeout> | undefined;

useTerminalStore.subscribe((state) => {
  const nextJson = JSON.stringify({
    tabsByChat: chatEntries(state.tabsByChat),
    activeByChat: chatEntries(state.activeByChat),
  });
  if (nextJson === lastPersistedTerminalJson) return;
  lastPersistedTerminalJson = nextJson;
  clearTimeout(terminalPersistTimer);
  terminalPersistTimer = setTimeout(() => {
    try {
      localStorage.setItem(STORAGE_KEY, nextJson);
    } catch {}
  }, 250);
});

export function terminalTabTitle(
  tab: Pick<TerminalTab, "title">,
  index: number,
  shown?: string | null,
): string {
  return tab.title || shown || `Terminal ${index + 1}`;
}

export function terminalsInTabs(tabsByChat: Record<string, TerminalTab[]>): Set<string> {
  return new Set(
    Object.values(tabsByChat).flatMap((tabs) => tabs.flatMap(terminalPanes).map((pane) => pane.id)),
  );
}
