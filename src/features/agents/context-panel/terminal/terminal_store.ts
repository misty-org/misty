// Adapted from desktop-cc-gui (MIT, Copyright (c) 2026 zhukunpenglinyutong).
import { create } from "zustand";
import { clearTerminalSessionState } from "./sessions";
import { terminalAPI } from "./terminal_api";

export interface TerminalPane {
  id: string;
  folder: string;
}

export interface TerminalTab {
  id: string;
  folder: string;
  title?: string;
  split?: "horizontal" | "vertical";
  panes?: TerminalPane[];
}

interface TerminalState {
  tabsByChat: Record<string, TerminalTab[]>;
  activeByChat: Record<string, string>;
  launchTabs: Record<string, string>;
  newTab: (chat: string, folder: string, title?: string) => string;
  selectTab: (chat: string, id: string) => void;
  closeTab: (chat: string, id: string) => void;
  renameTab: (chat: string, id: string, title: string) => void;
  reopenTab: (chat: string, id: string, folder: string) => void;
  ensureTab: (chat: string, folder: string, key: string, title: string) => string;
  splitTab: (chat: string, tabId: string, direction: "horizontal" | "vertical") => string | null;
  closePane: (chat: string, tabId: string, paneId: string) => void;
  moveChat: (from: string, to: string) => void;
  closeChat: (chat: string) => void;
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

function readSaved(): Pick<TerminalState, "tabsByChat" | "activeByChat" | "launchTabs"> {
  const empty = { tabsByChat: {}, activeByChat: {}, launchTabs: {} };
  try {
    const raw = localStorage.getItem(STORAGE_KEY);
    if (!raw) return empty;
    const saved = JSON.parse(raw) as Partial<typeof empty>;
    return {
      tabsByChat: saved.tabsByChat ?? {},
      activeByChat: saved.activeByChat ?? {},
      launchTabs: saved.launchTabs ?? {},
    };
  } catch {
    return empty;
  }
}

const without = <T>(record: Record<string, T>, key: string) =>
  Object.fromEntries(Object.entries(record).filter(([other]) => other !== key));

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
    if (closing?.panes?.length) {
      for (const pane of closing.panes) destroySession(pane.id);
    } else {
      destroySession(id);
    }
    set((s) => {
      const tabs = (s.tabsByChat[chat] ?? []).filter((tab) => tab.id !== id);
      const closedIndex = (s.tabsByChat[chat] ?? []).findIndex((tab) => tab.id === id);
      const nextActive =
        s.activeByChat[chat] === id
          ? (tabs[Math.min(closedIndex, tabs.length - 1)]?.id ?? "")
          : s.activeByChat[chat];
      const launchTabs = Object.fromEntries(
        Object.entries(s.launchTabs).filter(([, tab]) => tab !== id),
      );
      return {
        tabsByChat: { ...s.tabsByChat, [chat]: tabs },
        activeByChat: { ...s.activeByChat, [chat]: nextActive },
        launchTabs,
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

  ensureTab: (chat, folder, key, title) => {
    const slot = `${chat}\n${folder}\n${key}`;
    const saved = get().launchTabs[slot];
    if (saved && (get().tabsByChat[chat] ?? []).some((tab) => tab.id === saved)) {
      get().selectTab(chat, saved);
      get().renameTab(chat, saved, title);
      return saved;
    }
    const id = get().newTab(chat, folder, title);
    set((s) => ({ launchTabs: { ...s.launchTabs, [slot]: id } }));
    return id;
  },

  splitTab: (chat, tabId, direction) => {
    const existing = (get().tabsByChat[chat] ?? []).find((tab) => tab.id === tabId);
    if (!existing) return null;
    const paneId = newId();
    const currentPanes = existing.panes?.length
      ? existing.panes
      : [{ id: existing.id, folder: existing.folder }];
    const nextPanes = [...currentPanes, { id: paneId, folder: existing.folder }];
    set((s) => ({
      tabsByChat: {
        ...s.tabsByChat,
        [chat]: (s.tabsByChat[chat] ?? []).map((tab) =>
          tab.id === tabId ? { ...tab, split: direction, panes: nextPanes } : tab,
        ),
      },
    }));
    return paneId;
  },

  closePane: (chat, tabId, paneId) => {
    const existing = (get().tabsByChat[chat] ?? []).find((tab) => tab.id === tabId);
    if (!existing) return;
    const currentPanes = existing.panes?.length
      ? existing.panes
      : [{ id: existing.id, folder: existing.folder }];
    if (currentPanes.length <= 1) {
      get().closeTab(chat, tabId);
      return;
    }
    destroySession(paneId);
    const remaining = currentPanes.filter((pane) => pane.id !== paneId);
    set((s) => ({
      tabsByChat: {
        ...s.tabsByChat,
        [chat]: (s.tabsByChat[chat] ?? []).map((tab) =>
          tab.id === tabId
            ? {
                ...tab,
                panes: remaining.length > 1 ? remaining : undefined,
                split: remaining.length > 1 ? tab.split : undefined,
              }
            : tab,
        ),
      },
    }));
  },

  moveChat: (from, to) => {
    if (from === to || !get().tabsByChat[from]?.length) return;
    set((s) => ({
      tabsByChat: {
        ...without(s.tabsByChat, from),
        [to]: [...(s.tabsByChat[to] ?? []), ...(s.tabsByChat[from] ?? [])],
      },
      activeByChat: {
        ...without(s.activeByChat, from),
        [to]: s.activeByChat[from] || s.activeByChat[to] || "",
      },
      launchTabs: Object.fromEntries(
        Object.entries(s.launchTabs).map(([slot, id]) => [
          slot.startsWith(`${from}\n`) ? `${to}${slot.slice(from.length)}` : slot,
          id,
        ]),
      ),
    }));
  },

  closeChat: (chat) => {
    const tabs = get().tabsByChat[chat];
    if (!tabs) return;
    tabs.forEach((tab) => destroySession(tab.id));
    set((s) => ({
      tabsByChat: without(s.tabsByChat, chat),
      activeByChat: without(s.activeByChat, chat),
      launchTabs: Object.fromEntries(
        Object.entries(s.launchTabs).filter(([slot]) => !slot.startsWith(`${chat}\n`)),
      ),
    }));
  },
}));

useTerminalStore.subscribe((state) => {
  try {
    localStorage.setItem(
      STORAGE_KEY,
      JSON.stringify({
        tabsByChat: state.tabsByChat,
        activeByChat: state.activeByChat,
        launchTabs: state.launchTabs,
      }),
    );
  } catch {}
});

export function terminalTabTitle(
  tab: Pick<TerminalTab, "title">,
  index: number,
  shown?: string | null,
): string {
  return tab.title || shown || `Terminal ${index + 1}`;
}

export function terminalsInTabs(tabsByChat: Record<string, TerminalTab[]>): Set<string> {
  return new Set(Object.values(tabsByChat).flatMap((tabs) => tabs.map((tab) => tab.id)));
}
