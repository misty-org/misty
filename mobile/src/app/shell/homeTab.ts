import { create } from "zustand";
import { persist } from "zustand/middleware";
import { keptOnPhone } from "@/state/kept";

/** The app's places, in the order the bar has them. */
export type Tab = "build" | "inbox" | "social" | "search" | "profile";
/** The ones Misty can open on. */
export const starts = ["build", "inbox", "social"] as const satisfies readonly Tab[];
export type StartTab = (typeof starts)[number];

type HomeTab = {
  tab: Tab;
  /** The page the app opens on: Build, unless the person chose another. */
  start: StartTab;
};

/** The open tab. It is kept here because the tabs move into a column of their own as an iPad's window gets wider. */
export const useHomeTab = create<HomeTab>()(
  persist((): HomeTab => ({ tab: "build", start: "build" }), {
    name: "home-tab",
    storage: keptOnPhone(),
    // The open page itself isn't kept: Misty always opens on the one it starts with.
    partialize: ({ start }) => ({ start }) as HomeTab,
    // What an older Misty kept can be a page that has no tab anymore.
    merge: (kept, now) => {
      const start = starts.find((tab) => tab === (kept as { start?: string } | undefined)?.start) ?? now.start;
      return { tab: start, start };
    },
  }),
);

export const openTab = (tab: Tab) => useHomeTab.setState({ tab });

/** Goes to the page the app opens on. */
export const openStart = () => useHomeTab.setState(({ start }) => ({ tab: start }));
