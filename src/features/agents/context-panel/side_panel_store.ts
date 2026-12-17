import { chatOptions } from "@/features/settings/chat_options";
import { create } from "zustand";
import { createDeviceSetting } from "@/shared/lib/device_setting";

export const chatPanes = ["changes", "browser", "files", "terminal", "sideChat", "tasks"] as const;
export type ChatPane = (typeof chatPanes)[number];
export type ChatTool = ChatPane | "activity";

export const SIDE_PANEL_WIDTH = 520;
export const SIDE_PANEL_MIN_WIDTH = 380;
export const SIDE_PANEL_MAX_WIDTH = 1280;
export const CHAT_MIN_WIDTH = 360;
export const ACTIVITY_WIDTH = 320;
export const ACTIVITY_MIN_WIDTH = 256;
export const ACTIVITY_MAX_WIDTH = 560;

const isPane = (value: unknown): value is ChatPane => chatPanes.includes(value as ChatPane);

interface SidePanelState {
  panes: ChatPane[];
  active: ChatPane | null;
  panelOpen: boolean;
  widened: boolean;
  activity: boolean;
  parked: boolean;
  // Opening an alternate view must not overwrite the saved width for other tools.
  threadWide?: boolean;
  open(pane: ChatPane, alternate?: boolean): void;
  toggle(pane: ChatPane): void;
  close(pane: ChatPane): void;
  select(pane: ChatPane): void;
  hide(): void;
  togglePanel(): void;
  toggleWidened(): void;
  showActivity(): void;
  toggleActivity(): void;
  closeActivity(): void;
  park(): void;
  show(tool: ChatTool): void;
}

// T3 Code resolveSideThreadOpenTarget (3230a8a3, MIT © 2026 T3 Tools Inc.).
// Main uses the existing expanded chat area so the source stays mounted.
function threadWidth(state: SidePanelState, pane: ChatPane, alternate?: boolean) {
  if (pane !== "sideChat" && !(pane === "tasks" && alternate !== undefined)) return;
  if (
    state.active === pane &&
    !state.parked &&
    alternate === undefined &&
    state.threadWide !== undefined
  )
    return state.threadWide;
  const target = chatOptions().sideThreadOpenTarget;
  return alternate ? target === "panel" : target === "main";
}

export const useSidePanel = create<SidePanelState>((set, get) => ({
  panes: [],
  active: null,
  panelOpen: false,
  widened: false,
  activity: false,
  parked: false,
  open: (pane, alternate) =>
    set((state) => ({
      threadWide: threadWidth(state, pane, alternate),
      panes: state.panes.includes(pane) ? state.panes : [...state.panes, pane],
      active: pane,
      panelOpen: true,
      parked: false,
      activity: false,
    })),
  toggle: (pane) => {
    const { panes, active, parked } = get();
    if (!parked && panes.includes(pane) && active === pane) get().close(pane);
    else get().open(pane);
  },
  close: (pane) =>
    set((state) => {
      const index = state.panes.indexOf(pane);
      if (index < 0) return state;
      const panes = state.panes.filter((each) => each !== pane);
      const active =
        state.active === pane ? (panes[Math.min(index, panes.length - 1)] ?? null) : state.active;
      return {
        panes,
        active,
        widened: panes.length ? state.widened : false,
        threadWide:
          state.active !== pane
            ? state.threadWide
            : active
              ? threadWidth(state, active)
              : undefined,
      };
    }),
  select: (pane) =>
    set((state) => ({
      active: pane,
      threadWide: state.active === pane ? state.threadWide : threadWidth(state, pane),
    })),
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
  park: () =>
    set((state) => ({
      activity: false,
      panelOpen: false,
      parked: state.parked || state.panes.length > 0,
    })),
  show: (tool) => (tool === "activity" ? get().showActivity() : get().open(tool)),
}));

export const sidePanelWidened = (state: SidePanelState) => state.threadWide ?? state.widened;

export const sidePanelShown = (state: Pick<SidePanelState, "panes" | "panelOpen" | "parked">) =>
  (state.panelOpen || state.panes.length > 0) && !state.parked;

interface SavedSidePanel {
  panes: ChatPane[];
  active: ChatPane | null;
  widened: boolean;
}

const saved = createDeviceSetting<SavedSidePanel>({
  scope: "chat-side-panel",
  defaults: { panes: [], active: null, widened: false },
  normalize: (stored) => {
    const value = stored as Partial<SavedSidePanel>;
    const panes = [...new Set((value.panes ?? []).filter(isPane))];
    const active = isPane(value.active) && panes.includes(value.active) ? value.active : null;
    return {
      panes,
      active: active ?? panes[0] ?? null,
      widened: panes.length > 0 && value.widened === true,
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
    state.panes === previous.panes &&
    state.active === previous.active &&
    state.widened === previous.widened &&
    state.parked === previous.parked
  )
    return;
  clearTimeout(saveTimer);
  saveTimer = setTimeout(() => {
    const { panes, active, widened, parked } = useSidePanel.getState();
    saved
      .getState()
      .set(parked ? { panes: [], active: null, widened: false } : { panes, active, widened });
  }, 250);
});

export type ChatDialog =
  { kind: "memory" } | { kind: "connectors" } | { kind: "versions"; path: string };

export const useChatDialog = create<{
  open: ChatDialog | null;
  show(dialog: ChatDialog): void;
  close(): void;
}>((set) => ({
  open: null,
  show: (open) => set({ open }),
  close: () => set({ open: null }),
}));
