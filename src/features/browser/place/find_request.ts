import { create } from "zustand";

/** Opens find for the page on screen, from a menu or a shortcut. */
export const useFindRequest = create<{ asked: number; ask(): void }>((set) => ({
  asked: 0,
  ask: () => set(({ asked }) => ({ asked: asked + 1 })),
}));
