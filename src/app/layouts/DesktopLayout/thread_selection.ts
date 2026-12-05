import { create } from "zustand";

type ThreadSelection = {
  selected: string[];
  anchor: string | null;
  select(selected: string[], anchor?: string | null): void;
  drop(ids: string[]): void;
};

export const useThreadSelection = create<ThreadSelection>((set) => ({
  selected: [],
  anchor: null,
  select: (selected, anchor) =>
    set((state) => ({ selected, anchor: anchor === undefined ? state.anchor : anchor })),
  drop: (ids) =>
    set((state) => {
      const selected = state.selected.filter((id) => !ids.includes(id));
      return selected.length === state.selected.length ? state : { selected };
    }),
}));
