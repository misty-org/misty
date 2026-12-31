import { useCallback, useEffect, useRef, useState } from "react";

export const problemText = (error: unknown) => (error instanceof Error ? error.message : "Something went wrong. Try again.");

/** Something the person starts that may take a while or fail: whether it is going, and what went wrong. */
export function useAttempt() {
  const [busy, setBusy] = useState(false);
  const [problem, setProblem] = useState<string>();
  const going = useRef(false);
  /** Whether it worked. A second press while the first is going does nothing. */
  const attempt = useCallback(async (act: () => unknown) => {
    if (going.current) return false;
    going.current = true;
    setBusy(true);
    setProblem(undefined);
    try {
      await act();
      return true;
    } catch (error) {
      setProblem(problemText(error));
      return false;
    } finally {
      going.current = false;
      setBusy(false);
    }
  }, []);
  const clear = useCallback(() => setProblem(undefined), []);
  return { busy, problem, attempt, clear };
}

/** Loads what a page shows as it opens, and says why if it can't. */
export function useLoad(load: () => Promise<void>) {
  const { busy, problem, attempt } = useAttempt();
  const retry = useCallback(() => void attempt(load), [attempt, load]);
  useEffect(retry, [retry]);
  return { busy, problem, retry };
}
