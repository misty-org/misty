import { create } from "zustand";
import { persist } from "zustand/middleware";
import { currentSpaceId, useChats } from "@/model/chat_store";
import { keptOnPhone } from "@/model/kept";

/** The open Space's pages. */
export type SpaceTab = "work" | "tasks" | "social" | "library";
/** Those, and the person's Bots, which are the same in every Space. */
export type Tab = SpaceTab | "bots";

type HomeTab = {
  tab: Tab;
  /** The page the app opens on: the Bots, unless the person chose another. */
  start: Tab;
  /** The page each Space was left on. */
  left: Record<string, SpaceTab>;
};

/** The open tab. It is kept here because the tabs move into a column of their own as an iPad's window gets wider. */
export const useHomeTab = create<HomeTab>()(
  persist((): HomeTab => ({ tab: "bots", start: "bots", left: {} }), {
    name: "home-tab",
    storage: keptOnPhone(),
    // The open page itself isn't kept: Misty always opens on the one it starts with.
    partialize: ({ start, left }) => ({ start, left }) as HomeTab,
    merge: (kept, now) => {
      const { start = now.start, left = now.left } = (kept ?? {}) as Partial<HomeTab>;
      return { tab: start, start, left };
    },
  }),
);

export const openTab = (tab: Tab) =>
  useHomeTab.setState(({ left }) => ({ tab, left: tab === "bots" ? left : { ...left, [currentSpaceId()]: tab } }));

/** Goes to the page the app opens on. */
export const openStart = () => useHomeTab.setState(({ start }) => ({ tab: start }));

useChats.subscribe(({ spaceId }, before) => {
  // The first Spaces of an account aren't a switch, and neither is losing the last one.
  if (spaceId === before.spaceId || !spaceId || !before.spaceId) return;
  useHomeTab.setState(({ left }) => ({ tab: left[spaceId] ?? "work" }));
});
