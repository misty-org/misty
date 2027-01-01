import { browserAvailable } from "@shared/platform/os";
import { sideThreadOpenTarget } from "@features/settings/chatOptions";
import { create } from "zustand";
import { createDeviceSetting } from "@shared/lib/deviceSetting";

export const chatPanes = [
  "changes",
  "prs",
  "browser",
  "files",
  "terminal",
  "ports",
  "swarm",
  "simulator",
  "tasks",
] as const;
export type ChatPane = (typeof chatPanes)[number];
/** Memory is a window of its own, opened from Overview, not a pane. */
export type ChatTool = ChatPane | "activity" | "memory";

export const SIDE_PANEL_WIDTH = 520;
export const SIDE_PANEL_MIN_WIDTH = 380;
export const SIDE_PANEL_MAX_WIDTH = 1280;
export const CHAT_MIN_WIDTH = 360;
export const ACTIVITY_WIDTH = 320;
export const ACTIVITY_MIN_WIDTH = 256;
export const ACTIVITY_MAX_WIDTH = 560;

const isPane = (value: unknown): value is ChatPane => chatPanes.includes(value as ChatPane);

export interface PaneTab {
  id: string;
  pane: ChatPane;
}

/** Keeps `tabs` in sync even if a caller/test uses `setState({ panes, active })` directly. */
export function sidePanelTabs(
  state: Pick<SidePanelState, "tabs" | "panes" | "active" | "activeTabId">,
): { tabs: PaneTab[]; activeTabId: string | null } {
  const uniqueFromTabs: ChatPane[] = [];
  for (const tab of state.tabs) {
    if (!uniqueFromTabs.includes(tab.pane)) uniqueFromTabs.push(tab.pane);
  }
  const samePanes =
    uniqueFromTabs.length === state.panes.length &&
    uniqueFromTabs.every((pane, i) => pane === state.panes[i]);
  if (samePanes) {
    const activeTab =
      (state.activeTabId ? state.tabs.find((tab) => tab.id === state.activeTabId) : undefined) ??
      (state.active ? state.tabs.find((tab) => tab.pane === state.active) : undefined) ??
      state.tabs[0] ??
      null;
    if (activeTab && (!state.active || activeTab.pane === state.active)) {
      return { tabs: state.tabs, activeTabId: activeTab.id };
    }
    const matching = state.active ? state.tabs.find((tab) => tab.pane === state.active) : undefined;
    return { tabs: state.tabs, activeTabId: matching?.id ?? activeTab?.id ?? null };
  }
  const tabs = state.panes.map((pane) => ({ id: pane, pane }));
  const activeTabId =
    state.active && tabs.some((tab) => tab.id === state.active)
      ? state.active
      : (tabs[0]?.id ?? null);
  return { tabs, activeTabId };
}

function derive(tabs: PaneTab[], activeTabId: string | null) {
  const panes: ChatPane[] = [];
  for (const tab of tabs) {
    if (!panes.includes(tab.pane)) panes.push(tab.pane);
  }
  const activeTab =
    (activeTabId ? tabs.find((tab) => tab.id === activeTabId) : undefined) ?? tabs[0] ?? null;
  return {
    tabs,
    activeTabId: activeTab?.id ?? null,
    panes,
    active: activeTab?.pane ?? null,
  };
}

function nextTabId(tabs: readonly PaneTab[], pane: ChatPane): string {
  const taken = new Set(tabs.map((tab) => tab.id));
  if (!taken.has(pane)) return pane;
  let n = 2;
  while (taken.has(`${pane}:${n}`)) n++;
  return `${pane}:${n}`;
}

interface SidePanelState {
  tabs: PaneTab[];
  activeTabId: string | null;
  panes: ChatPane[];
  active: ChatPane | null;
  panelOpen: boolean;
  widened: boolean;
  activity: boolean;
  parked: boolean;
  // Opening an alternate view must not overwrite the saved width for other tools.
  threadWide?: boolean;
  open(pane: ChatPane, alternate?: boolean): void;
  spawn(pane: ChatPane, alternate?: boolean): string;
  /** Adds a pane behind the one in front, and leaves a shut panel shut. */
  add(pane: ChatPane): string;
  toggle(pane: ChatPane): void;
  close(pane: ChatPane): void;
  closeTab(id: string): void;
  select(pane: ChatPane): void;
  selectTab(id: string): void;
  reorder(pane: ChatPane, index: number): void;
  reorderTab(id: string, index: number): void;
  hide(): void;
  togglePanel(): void;
  toggleWidened(): void;
  showActivity(): void;
  toggleActivity(): void;
  closeActivity(): void;
  show(tool: ChatPane | "activity"): void;
}

// Main uses the existing expanded chat area so the source stays mounted.
function threadWidth(state: SidePanelState, pane: ChatPane, alternate?: boolean) {
  if (pane !== "tasks" || alternate === undefined) return;
  const target = sideThreadOpenTarget();
  return alternate ? target === "panel" : target === "main";
}

export const useSidePanel = create<SidePanelState>((set, get) => ({
  tabs: [],
  activeTabId: null,
  panes: [],
  active: null,
  panelOpen: false,
  widened: false,
  activity: false,
  parked: false,
  open: (pane, alternate) =>
    set((state) => {
      if (pane === "browser" && !browserAvailable()) return state;
      const current = sidePanelTabs(state);
      const existing =
        (current.activeTabId
          ? current.tabs.find((tab) => tab.id === current.activeTabId && tab.pane === pane)
          : undefined) ?? current.tabs.find((tab) => tab.pane === pane);
      const nextTab = existing ?? { id: nextTabId(current.tabs, pane), pane };
      const tabs = existing ? current.tabs : [...current.tabs, nextTab];
      return {
        ...derive(tabs, nextTab.id),
        threadWide: threadWidth(state, pane, alternate),
        panelOpen: true,
        parked: false,
        activity: false,
      };
    }),
  spawn: (pane, alternate) => {
    // Browser and Ports are singletons beside a chat.
    if (pane === "browser" || pane === "ports") {
      get().open(pane);
      return pane;
    }
    let createdId: string = pane;
    set((state) => {
      const current = sidePanelTabs(state);
      createdId = nextTabId(current.tabs, pane);
      const tabs = [...current.tabs, { id: createdId, pane }];
      return {
        ...derive(tabs, createdId),
        threadWide: threadWidth(state, pane, alternate),
        panelOpen: true,
        parked: false,
        activity: false,
      };
    });
    return createdId;
  },
  add: (pane) => {
    const state = get();
    const current = sidePanelTabs(state);
    const open = current.tabs.find((tab) => tab.pane === pane);
    if (open) return open.id;
    const id = nextTabId(current.tabs, pane);
    set({
      ...derive([...current.tabs, { id, pane }], current.activeTabId),
      parked: !sidePanelShown(state),
    });
    return id;
  },
  toggle: (pane) => {
    const { panes, active, parked } = get();
    if (!parked && panes.includes(pane) && active === pane) get().close(pane);
    else get().open(pane);
  },
  close: (pane) => {
    const current = sidePanelTabs(get());
    const target =
      (current.activeTabId
        ? current.tabs.find((tab) => tab.id === current.activeTabId && tab.pane === pane)
        : undefined) ?? [...current.tabs].reverse().find((tab) => tab.pane === pane);
    if (target) get().closeTab(target.id);
  },
  closeTab: (id) =>
    set((state) => {
      const current = sidePanelTabs(state);
      const index = current.tabs.findIndex((tab) => tab.id === id);
      if (index < 0) return state;
      const closing = current.tabs[index]!;
      const tabs = current.tabs.filter((tab) => tab.id !== id);
      const nextActiveId =
        current.activeTabId === id
          ? (tabs[Math.min(index, tabs.length - 1)]?.id ?? null)
          : current.activeTabId;
      const derived = derive(tabs, nextActiveId);
      return {
        ...derived,
        widened: derived.tabs.length ? state.widened : false,
        threadWide:
          current.activeTabId !== closing.id
            ? state.threadWide
            : derived.active
              ? threadWidth(state, derived.active)
              : undefined,
      };
    }),
  select: (pane) =>
    set((state) => {
      const current = sidePanelTabs(state);
      const target =
        (current.activeTabId
          ? current.tabs.find((tab) => tab.id === current.activeTabId && tab.pane === pane)
          : undefined) ?? current.tabs.find((tab) => tab.pane === pane);
      if (!target) {
        return {
          active: pane,
          threadWide: state.active === pane ? state.threadWide : threadWidth(state, pane),
        };
      }
      return {
        ...derive(current.tabs, target.id),
        threadWide: state.active === pane ? state.threadWide : threadWidth(state, pane),
      };
    }),
  selectTab: (id) =>
    set((state) => {
      const current = sidePanelTabs(state);
      const target = current.tabs.find((tab) => tab.id === id);
      if (!target) return state;
      return {
        ...derive(current.tabs, target.id),
        threadWide:
          state.active === target.pane ? state.threadWide : threadWidth(state, target.pane),
      };
    }),
  reorder: (pane, index) =>
    set((state) => {
      const current = sidePanelTabs(state);
      const from = state.panes.indexOf(pane);
      if (from < 0) return state;
      const clamped = Math.max(0, Math.min(state.panes.length - 1, index));
      if (from === clamped) return state;
      const nextOrder = [...state.panes];
      nextOrder.splice(from, 1);
      nextOrder.splice(clamped, 0, pane);
      const tabs = nextOrder.flatMap((kind) => current.tabs.filter((tab) => tab.pane === kind));
      return derive(tabs, current.activeTabId);
    }),
  reorderTab: (id, index) =>
    set((state) => {
      const current = sidePanelTabs(state);
      const from = current.tabs.findIndex((tab) => tab.id === id);
      if (from < 0) return state;
      const clamped = Math.max(0, Math.min(current.tabs.length - 1, index));
      if (from === clamped) return state;
      const tabs = [...current.tabs];
      const [moved] = tabs.splice(from, 1);
      tabs.splice(clamped, 0, moved!);
      return derive(tabs, current.activeTabId);
    }),
  hide: () => set({ panelOpen: false, widened: false, parked: true }),
  togglePanel: () => {
    if (sidePanelShown(get())) get().hide();
    else set({ panelOpen: true, parked: false, activity: false });
  },
  toggleWidened: () =>
    set((state) =>
      state.threadWide === undefined
        ? { widened: !state.widened }
        : { threadWide: !state.threadWide },
    ),
  showActivity: () =>
    set((state) => ({
      activity: true,
      panelOpen: false,
      widened: false,
      parked: state.parked || state.panes.length > 0,
    })),
  toggleActivity: () => (get().activity ? get().closeActivity() : get().showActivity()),
  closeActivity: () => set({ activity: false }),
  show: (tool) => (tool === "activity" ? get().showActivity() : get().open(tool)),
}));

export const sidePanelWidened = (state: SidePanelState) => state.threadWide ?? state.widened;

export const sidePanelShown = (state: Pick<SidePanelState, "panes" | "panelOpen" | "parked">) =>
  (state.panelOpen || state.panes.length > 0) && !state.parked;

interface SavedSidePanel {
  tabs?: PaneTab[];
  activeTabId?: string | null;
  panes: ChatPane[];
  active: ChatPane | null;
  widened: boolean;
}

const saved = createDeviceSetting<SavedSidePanel>({
  scope: "chat-side-panel",
  defaults: { tabs: [], activeTabId: null, panes: [], active: null, widened: false },
  normalize: (stored) => {
    const value = stored as Partial<SavedSidePanel>;
    let tabs: PaneTab[];
    if (Array.isArray(value.tabs) && value.tabs.length > 0) {
      const seen = new Set<string>();
      tabs = [];
      for (const item of value.tabs) {
        if (!item || typeof item.id !== "string" || !isPane(item.pane) || seen.has(item.id))
          continue;
        if ((item.pane === "browser" || item.pane === "ports") && item.id !== item.pane) continue;
        seen.add(item.id);
        tabs.push({ id: item.id, pane: item.pane });
      }
    } else {
      tabs = [...new Set((value.panes ?? []).filter(isPane))].map((pane) => ({ id: pane, pane }));
    }
    const wantedId =
      typeof value.activeTabId === "string" && tabs.some((tab) => tab.id === value.activeTabId)
        ? value.activeTabId
        : isPane(value.active)
          ? (tabs.find((tab) => tab.pane === value.active)?.id ?? null)
          : null;
    const derived = derive(tabs, wantedId);
    return {
      ...derived,
      widened: derived.tabs.length > 0 && value.widened === true,
    };
  },
});

useSidePanel.setState(saved.getState().value);

let restored = false;
let touchedEarly = false;
let applying = false;
saved.subscribe((state) => {
  if (!state.loaded) return;
  const first = !restored;
  restored = true;
  applying = true;
  if (first && !touchedEarly) useSidePanel.setState(state.value);
  applying = false;
});

let saveTimer: ReturnType<typeof setTimeout> | undefined;
useSidePanel.subscribe((state, previous) => {
  if (applying) return;
  if (!restored) touchedEarly = true;
  if (
    state.tabs === previous.tabs &&
    state.activeTabId === previous.activeTabId &&
    state.panes === previous.panes &&
    state.active === previous.active &&
    state.widened === previous.widened &&
    state.parked === previous.parked
  )
    return;
  clearTimeout(saveTimer);
  saveTimer = setTimeout(() => {
    const { tabs, activeTabId, panes, active, widened, parked } = useSidePanel.getState();
    saved
      .getState()
      .set(
        parked
          ? { tabs: [], activeTabId: null, panes: [], active: null, widened: false }
          : { tabs, activeTabId, panes, active, widened },
      );
  }, 250);
});

export type ChatDialog = { kind: "versions"; path: string } | { kind: "memory" };

export const useChatDialog = create<{
  open: ChatDialog | null;
  show(dialog: ChatDialog): void;
  close(): void;
}>((set) => ({
  open: null,
  show: (open) => set({ open }),
  close: () => set({ open: null }),
}));

export const openMemory = () => useChatDialog.getState().show({ kind: "memory" });
