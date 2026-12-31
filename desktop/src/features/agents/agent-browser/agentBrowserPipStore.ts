import { create } from "zustand";

export interface AgentBrowserPipTarget {
  conversationId: string;
  scope: string;
  viewId: string;
  url: string;
  title?: string;
  runId?: string;
}

interface PipPosition {
  x: number;
  y: number;
  wide: boolean;
}

const POS_KEY = "misty.agentBrowserPip.pos";

function readPos(): PipPosition {
  try {
    const raw = window.localStorage.getItem(POS_KEY);
    if (raw) {
      const parsed = JSON.parse(raw) as Partial<PipPosition>;
      if (typeof parsed.x === "number" && typeof parsed.y === "number") {
        return { x: parsed.x, y: parsed.y, wide: Boolean(parsed.wide) };
      }
    }
  } catch {}
  return { x: 24, y: 24, wide: false };
}

function savePos(pos: PipPosition) {
  try {
    window.localStorage.setItem(POS_KEY, JSON.stringify(pos));
  } catch {}
}

interface AgentBrowserPipState {
  target: AgentBrowserPipTarget | null;
  pos: PipPosition;
  open(target: AgentBrowserPipTarget): void;
  close(): void;
  setPosition(x: number, y: number, persist?: boolean): void;
  persistPosition(): void;
  toggleWide(): void;
}

export const useAgentBrowserPip = create<AgentBrowserPipState>((set, get) => ({
  target: null,
  pos: readPos(),
  open: (target) => set({ target }),
  close: () => set({ target: null }),
  setPosition: (x, y, persist = true) => {
    const prev = get().pos;
    if (prev.x === x && prev.y === y) {
      if (persist) savePos(prev);
      return;
    }
    const next = { ...prev, x, y };
    if (persist) savePos(next);
    set({ pos: next });
  },
  persistPosition: () => {
    savePos(get().pos);
  },
  toggleWide: () => {
    const next = { ...get().pos, wide: !get().pos.wide };
    savePos(next);
    set({ pos: next });
  },
}));
