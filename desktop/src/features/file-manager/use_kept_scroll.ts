import { useEffect, useRef, useState, type UIEvent } from "react";

const zoneOf = (element: HTMLElement) => element.dataset.collectionZone;
const zonesIn = (area: HTMLElement) => [
  ...area.querySelectorAll<HTMLElement>("[data-collection-zone]"),
];

/**
 * Puts the list, or each column, back where it was scrolled when its tab last showed, and keeps
 * where it goes from there. While it is back where it was, the picked item isn't scrolled to.
 */
export function useKeptScroll({
  area,
  kept,
  place,
  drawn,
  reveal,
}: {
  area: HTMLElement | null;
  kept: Map<string, number>;
  place: string;
  drawn: boolean;
  reveal: string | undefined;
}) {
  const waiting = useRef<Map<string, number> | null>(null);
  waiting.current ??= new Map(kept);
  const [first] = useState(() => (kept.has(place) ? reveal : undefined));
  const moved = useRef(false);
  if (reveal !== first) moved.current = true;

  useEffect(() => {
    const back = waiting.current;
    if (!area || !drawn || !back?.size) return;
    const restore = (element: HTMLElement, key: string | undefined) => {
      const top = key === undefined ? undefined : back.get(key);
      if (key === undefined || top === undefined) return;
      back.delete(key);
      element.scrollTop = top;
    };
    restore(area, place);
    for (const zone of zonesIn(area))
      if (zone.getAttribute("aria-busy") !== "true") restore(zone, zoneOf(zone));
  });

  const before = useRef(place);
  useEffect(() => {
    if (before.current === place) return;
    before.current = place;
    const still = new Set(area ? zonesIn(area).map(zoneOf) : []);
    for (const map of [kept, waiting.current])
      for (const key of [...(map?.keys() ?? [])]) if (!still.has(key)) map?.delete(key);
  }, [area, kept, place]);

  return {
    reveal: moved.current ? reveal : undefined,
    onScrollCapture: (event: UIEvent<HTMLElement>) => {
      const element = event.target as HTMLElement;
      const key = element === area ? place : zoneOf(element);
      if (!drawn || key === undefined || waiting.current?.has(key)) return;
      kept.set(key, element.scrollTop);
    },
  };
}
