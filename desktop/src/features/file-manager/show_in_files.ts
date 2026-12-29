import { useEffect } from "react";
import { create } from "zustand";
import type { FilesPlace } from "./model";
import { activeTab, type TabsStore } from "./store/tabs_store";

interface Shown {
  place: FilesPlace;
  /** Items to select there. */
  select?: string[];
}

const useShown = create<{ next: Shown | null }>(() => ({ next: null }));

/** Asks the Files page for a place. A page that isn't open yet goes there once it is. */
export const showInFiles = (place: FilesPlace, select?: string[]) =>
  useShown.setState({ next: { place, select } });

/** Goes where the rest of Misty asked, in the Files page that is in use. */
export function useShownInFiles(tabs: TabsStore, focused: boolean) {
  const next = useShown((state) => state.next);
  useEffect(() => {
    if (!next || !focused) return;
    useShown.setState({ next: null });
    const { store } = activeTab(tabs.getState()).pane;
    store.getState().go(next.place, { select: next.select, root: true });
    tabs.getState().focusItems();
  }, [next, focused, tabs]);
}
