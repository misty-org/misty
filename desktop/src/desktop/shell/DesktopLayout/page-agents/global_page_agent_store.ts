import { create } from "zustand";

const DEFAULT_WIDTH = 384;
const MIN_WIDTH = 320;
const MAX_WIDTH = 640;
const WIDTH_STORAGE_KEY = "misty.global-page-agent.width.v1";

function loadWidth(): number {
  try {
    const raw = window.localStorage.getItem(WIDTH_STORAGE_KEY);
    const parsed = raw ? Number(raw) : NaN;
    if (Number.isFinite(parsed) && parsed >= MIN_WIDTH && parsed <= MAX_WIDTH) {
      return Math.round(parsed);
    }
  } catch {
    // Ignore storage access failures.
  }
  return DEFAULT_WIDTH;
}

function saveWidth(width: number) {
  try {
    window.localStorage.setItem(WIDTH_STORAGE_KEY, String(Math.round(width)));
  } catch {
    // Ignore storage access failures.
  }
}

interface GlobalPageAgentState {
  open: boolean;
  width: number;
  /** Currently displayed chat session ID, or undefined for the new-chat composer. */
  chat: string | undefined;
  /** When true, page context is withheld from outgoing messages. */
  kept: boolean;
  toggle(): void;
  setOpen(open: boolean): void;
  setWidth(width: number, persist?: boolean): void;
  show(chat: string | undefined): void;
  toggleKept(): void;
}

export const GLOBAL_PAGE_AGENT_DEFAULT_WIDTH = DEFAULT_WIDTH;
export const GLOBAL_PAGE_AGENT_MIN_WIDTH = MIN_WIDTH;
export const GLOBAL_PAGE_AGENT_MAX_WIDTH = MAX_WIDTH;

export const useGlobalPageAgent = create<GlobalPageAgentState>((set) => ({
  open: false,
  width: typeof window !== "undefined" ? loadWidth() : DEFAULT_WIDTH,
  chat: undefined,
  kept: false,
  toggle: () => set((state) => ({ open: !state.open })),
  setOpen: (open) => set({ open }),
  setWidth: (width, persist = false) => {
    const clamped = Math.round(Math.min(MAX_WIDTH, Math.max(MIN_WIDTH, width)));
    if (persist) saveWidth(clamped);
    set({ width: clamped });
  },
  show: (chat) => set({ chat }),
  toggleKept: () => set((state) => ({ kept: !state.kept })),
}));
