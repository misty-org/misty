import { create } from "zustand";

export type AccountPresence = "online" | "idle" | "dnd" | "offline";

export const useAccountPresence = create<{
  byUser: Record<string, AccountPresence>;
  customByUser: Record<string, string>;
  activityByUser: Record<string, string>;
  myCustom: string;
  myActivity: string;
}>(() => ({
  byUser: {},
  customByUser: {},
  activityByUser: {},
  myCustom: "",
  myActivity: "",
}));
