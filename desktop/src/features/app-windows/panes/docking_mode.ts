import { create } from "zustand";

interface DockingModeState {
  /** The pages are locked, and their tabs and panes can be moved around. */
  on: boolean;
  start(): void;
  stop(): void;
  toggle(): void;
}

export const useDockingMode = create<DockingModeState>((set, get) => ({
  on: false,
  start: () => set({ on: true }),
  stop: () => set({ on: false }),
  toggle: () => set({ on: !get().on }),
}));
