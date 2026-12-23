import { useCallback, useEffect, useLayoutEffect, useRef, useState } from "react";

export type SearchSource<Hit> = (signal: AbortSignal) => Promise<Hit[]>;

interface Found<Hit> {
  key: string;
  hits: Hit[];
  waiting: number;
  /** Why the first source that failed did. */
  problem?: unknown;
}

/**
 * Asks everything that has to be asked, once typing pauses, and shows each answer as it comes. `key`
 * is what is searched for and where: another one starts over, and an empty one asks nothing.
 */
export function useSearchSources<Hit>(key: string, sources: () => SearchSource<Hit>[]) {
  const [round, setRound] = useState(0);
  const [found, setFound] = useState<Found<Hit>>({ key: "", hits: [], waiting: 0 });
  const latest = useRef(sources);
  useLayoutEffect(() => {
    latest.current = sources;
  });
  useEffect(() => {
    const asked = key ? latest.current() : [];
    setFound({ key, hits: [], waiting: asked.length });
    if (!asked.length) return;
    const controller = new AbortController();
    const { signal } = controller;
    const put = (change: (current: Found<Hit>) => Partial<Found<Hit>>) => {
      if (signal.aborted) return;
      setFound((current) => ({ ...current, ...change(current), waiting: current.waiting - 1 }));
    };
    const timer = setTimeout(() => {
      for (const source of asked)
        source(signal).then(
          (hits) => put((current) => ({ hits: [...current.hits, ...hits] })),
          (problem: unknown) => put((current) => ({ problem: current.problem ?? problem })),
        );
    }, 180);
    return () => {
      clearTimeout(timer);
      controller.abort();
    };
  }, [key, round]);
  const current = found.key === key;
  return {
    hits: current ? found.hits : none,
    waiting: current ? found.waiting > 0 : Boolean(key),
    problem: current ? found.problem : undefined,
    retry: useCallback(() => setRound((count) => count + 1), []),
  };
}

const none: never[] = [];
