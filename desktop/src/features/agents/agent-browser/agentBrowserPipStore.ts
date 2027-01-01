import { create } from "zustand";

/** An agent's page, by its tab and the chat it belongs to. */
export interface FloatingPage {
  conversationId: string;
  scope: string;
}

interface PipPosition {
  x: number;
  y: number;
  wide: boolean;
}

const POS_KEY = "misty.agentBrowserPip.pos";
/** From the lower right corner, clear of the composer. */
const FIRST_POS: PipPosition = { x: 24, y: 168, wide: false };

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
  return FIRST_POS;
}

function savePos(pos: PipPosition) {
  try {
    window.localStorage.setItem(POS_KEY, JSON.stringify(pos));
  } catch {}
}

interface AgentBrowserPipState {
  pos: PipPosition;
  /** The chats on screen in this window, and how often each one is. */
  shown: Record<string, number>;
  /** The run each chat's picture was closed for. It stays closed until the chat's next run. */
  closed: Record<string, string>;
  /** A page the person chose to float. It floats over the whole window while its chat isn't on screen. */
  pinned: FloatingPage | null;
  /** The page shown in the small window over other apps. */
  popped: FloatingPage | null;
  chatShown(conversationId: string): () => void;
  pin(page: FloatingPage): void;
  popOut(page: FloatingPage): void;
  /** It is back from its small window, or that window is gone. */
  popIn(): void;
  close(conversationId: string, runId: string | undefined): void;
  unpin(conversationId: string): void;
  setPosition(x: number, y: number, persist?: boolean): void;
  persistPosition(): void;
  toggleWide(): void;
}

const without = <T>(record: Record<string, T>, key: string) => {
  const rest = { ...record };
  delete rest[key];
  return rest;
};

export const useAgentBrowserPip = create<AgentBrowserPipState>((set, get) => {
  const count = (conversationId: string, by: number) =>
    set(({ shown }) => {
      const now = (shown[conversationId] ?? 0) + by;
      return {
        shown: now > 0 ? { ...shown, [conversationId]: now } : without(shown, conversationId),
      };
    });
  return {
    pos: readPos(),
    shown: {},
    closed: {},
    pinned: null,
    popped: null,
    chatShown: (conversationId) => {
      count(conversationId, 1);
      return () => count(conversationId, -1);
    },
    pin: (page) =>
      set(({ closed }) => ({ pinned: page, closed: without(closed, page.conversationId) })),
    popOut: (page) =>
      set(({ closed, pinned }) => ({
        popped: page,
        pinned: pinned?.conversationId === page.conversationId ? null : pinned,
        closed: without(closed, page.conversationId),
      })),
    popIn: () => set({ popped: null }),
    close: (conversationId, runId) =>
      set(({ closed, pinned }) => ({
        closed: { ...closed, [conversationId]: runId ?? "" },
        pinned: pinned?.conversationId === conversationId ? null : pinned,
      })),
    unpin: (conversationId) =>
      set(({ pinned }) => ({
        pinned: pinned?.conversationId === conversationId ? null : pinned,
      })),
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
  };
});
