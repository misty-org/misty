import { useLayoutEffect, useState, type RefObject } from "react";
import { create } from "zustand";
import { hostShown } from "@/features/browser/webviews/host_shown";

const shownPlaces = new Set<symbol>();
const useHolder = create<{ holder: symbol | null }>(() => ({ holder: null }));
const hold = (holder: symbol | null) => useHolder.setState({ holder });

/**
 * A web page can be in one place at a time, and chats side by side each have a toolkit. The
 * browser that came on screen last holds the tabs, and hands them on when it goes.
 */
export function useBrowserPlace(ref: RefObject<HTMLElement | null>) {
  const [place] = useState(() => Symbol("browser"));
  const holder = useHolder((state) => state.holder);
  useLayoutEffect(() => {
    const host = ref.current;
    if (!host) return;
    const leave = () => {
      shownPlaces.delete(place);
      if (useHolder.getState().holder === place) hold([...shownPlaces].at(-1) ?? null);
    };
    const check = () => {
      const shown = hostShown(host);
      if (shown === shownPlaces.has(place)) return;
      if (!shown) return leave();
      shownPlaces.add(place);
      hold(place);
    };
    const resize = new ResizeObserver(check);
    resize.observe(host);
    const kept = new MutationObserver(check);
    kept.observe(document.body, {
      subtree: true,
      attributes: true,
      attributeFilter: ["hidden", "data-tab-kept"],
    });
    check();
    return () => {
      resize.disconnect();
      kept.disconnect();
      leave();
    };
  }, [place, ref]);
  return {
    held: holder === place,
    elsewhere: holder !== null && holder !== place,
    take: () => hold(place),
  };
}
