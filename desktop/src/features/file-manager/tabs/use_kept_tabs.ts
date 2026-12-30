import { useEffect } from "react";
import { savedTabsOf, useSavedTabs } from "@/features/file-manager/store/saved_tabs";
import type { TabsStore } from "@/features/file-manager/store/tabs_store";

const SETTLE_MS = 250;

/** Remembers which places the tabs are on, for the next time Files opens on this computer. */
export function useKeptTabs(tabs: TabsStore) {
  useEffect(() => {
    let kept = JSON.stringify(useSavedTabs.getState().value);
    let timer: ReturnType<typeof setTimeout> | undefined;
    const keep = () => {
      clearTimeout(timer);
      timer = undefined;
      const next = savedTabsOf(tabs.getState());
      const text = JSON.stringify(next);
      if (text === kept) return;
      kept = text;
      useSavedTabs.getState().set(next);
    };
    const stop = tabs.subscribe((now, before) => {
      if (now.sides === before.sides && now.active === before.active && now.split === before.split)
        return;
      clearTimeout(timer);
      timer = setTimeout(keep, SETTLE_MS);
    });
    const leave = () => {
      if (timer !== undefined) keep();
    };
    window.addEventListener("pagehide", leave);
    return () => {
      window.removeEventListener("pagehide", leave);
      stop();
      leave();
    };
  }, [tabs]);
}
