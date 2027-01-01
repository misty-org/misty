import { useCallback, useEffect, useRef, useState } from "react";
import { problemText } from "@/features/account/useAttempt";

/** What a computer answers while a page is open. What it said last stays while it is asked again. */
export function useAsked<T>(ask: () => Promise<T>) {
  const [value, setValue] = useState<T>();
  const [problem, setProblem] = useState<string>();
  const latest = useRef(0);
  const reload = useCallback(async () => {
    const mine = ++latest.current;
    try {
      const answer = await ask();
      if (mine !== latest.current) return;
      setValue(answer);
      setProblem(undefined);
    } catch (error) {
      if (mine === latest.current) setProblem(problemText(error));
    }
  }, [ask]);
  useEffect(() => {
    void reload();
    return () => void latest.current++;
  }, [reload]);
  return { value, setValue, problem, reload };
}
