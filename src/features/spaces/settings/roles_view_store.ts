import { create } from "zustand";

export type RolesPick = { kind: "role" | "channel"; id: string };

interface RolesViewState {
  bySpace: Record<string, RolesPick | undefined>;
  show(spaceId: string, pick: RolesPick): void;
  close(spaceId: string): void;
}

export const useRolesView = create<RolesViewState>((set) => ({
  bySpace: {},
  show: (spaceId, pick) => set((state) => ({ bySpace: { ...state.bySpace, [spaceId]: pick } })),
  close: (spaceId) => set((state) => ({ bySpace: { ...state.bySpace, [spaceId]: undefined } })),
}));
