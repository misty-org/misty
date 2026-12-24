import { useEffect, useMemo, useState } from "react";
import { isComputer } from "./computer_source";
import { useFilePlaces } from "./file_places";
import type { FilePlace, FileSource, Listed, PhoneFile } from "./source";

/** What one place has. Without `files` it is still looking, and `silent` says that it gave no answer. */
export type PlaceFound = { place: FilePlace; source: FileSource; files?: PhoneFile[]; more?: boolean; silent?: boolean };

/** How many a place shows beside all the other results. Its own page has the rest. */
export const mostShown = 5;
/** After this long a computer is left out, in milliseconds. */
const longest = 10_000;
/** Fewer letters than this match nearly everything. */
const fewest = 2;

/**
 * Whether a place can be looked through while someone types. A computer has to be open already: asking one that isn't
 * could show a question on its screen, or wait for one that is asleep. A storage has no index, so looking through it
 * asks for every folder. That is done from its own page only.
 */
export const isReady = (source: FileSource) => Boolean(source.find) && !source.far && (!isComputer(source) || source.isOpen());

/** Looks in every place at once, and tells about each as soon as it has answered. No place waits for another. */
export function findInPlaces(places: readonly { place: FilePlace; source: FileSource }[], words: string, told: (found: PlaceFound) => void, signal: AbortSignal) {
  for (const { place, source } of places) {
    let over = false;
    const tell = (files?: Listed) => {
      if (over || signal.aborted) return;
      over = true;
      clearTimeout(timer);
      told({ place, source, files: (files ?? []).slice(0, mostShown), more: (files?.length ?? 0) > mostShown, silent: !files });
    };
    const timer = setTimeout(tell, longest);
    source.find!(words, signal).then(tell, () => tell());
  }
}

/** Files by name in Misty's folder, the picked folders and the computers that are open, for the search of the whole app. */
export function useFilesFound(words: string): PlaceFound[] {
  const { places, sourceOf } = useFilePlaces();
  const asked = words.trim();
  const [found, setFound] = useState<{ asked: string; byPlace: Record<string, PlaceFound> }>({ asked: "", byPlace: {} });
  const wanted = asked.length >= fewest;
  const ready = useMemo(
    () => (wanted ? places.map((place) => ({ place, source: sourceOf(place) })).filter(({ source }) => isReady(source)) : []),
    // Whether a computer is open is looked at again for every search.
    // eslint-disable-next-line react-hooks/exhaustive-deps
    [asked, places, sourceOf, wanted],
  );
  useEffect(() => {
    if (!ready.length) return;
    const turn = new AbortController();
    const told = (item: PlaceFound) =>
      setFound((last) => ({ asked, byPlace: { ...(last.asked === asked ? last.byPlace : {}), [item.place.id]: item } }));
    const timer = setTimeout(() => findInPlaces(ready, asked, told, turn.signal), 300);
    return () => {
      clearTimeout(timer);
      turn.abort();
    };
  }, [asked, ready]);
  return ready.map(({ place, source }) => (found.asked === asked ? found.byPlace[place.id] : undefined) ?? { place, source });
}
