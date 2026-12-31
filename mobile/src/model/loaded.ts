import { useWhenConnectionBack } from "@misty-ui/mobile";
import { useCallback, useEffect, useRef, useState } from "react";
import { reasonOf } from "./reason";

type State<Answer> = { key: string; answer?: Answer; problem?: string; loading: boolean };

/**
 * Loads something for the page that shows it, again whenever `key` changes, and keeps the last answer
 * while it loads again. What failed is loaded again once the connection is back. An empty key asks for nothing.
 */
export function useLoaded<Answer>(key: string, load: (signal: AbortSignal) => Promise<Answer>) {
  const [state, setState] = useState<State<Answer>>({ key, loading: Boolean(key) });
  const [turn, setTurn] = useState(0);
  const latest = useRef(load);
  useEffect(() => {
    latest.current = load;
  });
  useEffect(() => {
    if (!key) return;
    const stop = new AbortController();
    setState((before) =>
      before.key === key ? { ...before, loading: true } : { key, loading: true },
    );
    latest.current(stop.signal).then(
      (answer) => {
        if (!stop.signal.aborted) setState({ key, answer, loading: false });
      },
      (reason: unknown) => {
        if (!stop.signal.aborted)
          setState((before) => ({ ...before, key, problem: reasonOf(reason), loading: false }));
      },
    );
    return () => stop.abort();
  }, [key, turn]);
  const reload = useCallback(() => setTurn((count) => count + 1), []);
  const shown = state.key === key ? state : { key, loading: Boolean(key) };
  useWhenConnectionBack(shown.problem ? reload : undefined);
  return { answer: shown.answer, problem: shown.problem, loading: shown.loading, reload };
}
