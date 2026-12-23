import { create } from "zustand";

export type AccountPresence = "online" | "idle" | "dnd" | "offline";

export const useAccountPresence = create<{
  byUser: Record<string, AccountPresence>;
  customByUser: Record<string, string>;
  myCustom: string;
}>(() => ({
  byUser: {},
  customByUser: {},
  myCustom: "",
}));
