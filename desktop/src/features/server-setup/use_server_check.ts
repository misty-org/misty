import { useCallback, useEffect, useRef, useState } from "react";
import { errorText } from "@/shared/lib/format";
import {
  serverWizard,
  type CheckFacts,
  type CheckInput,
  type ServerCheckStep,
  type ServerWizardCheck,
} from "./server_wizard";

/** Runs one of the wizard's checks. Only the newest answer counts. */
export function useServerCheck<Step extends ServerCheckStep>(step: Step) {
  const [check, setCheck] = useState<ServerWizardCheck<CheckFacts[Step]> | null>(null);
  const [error, setError] = useState("");
  const [busy, setBusy] = useState(false);
  const newest = useRef(0);
  useEffect(
    () => () => {
      newest.current = -1;
    },
    [],
  );

  const run = useCallback(
    async (input: CheckInput[Step]): Promise<ServerWizardCheck<CheckFacts[Step]> | null> => {
      const mine = Math.max(0, newest.current) + 1;
      newest.current = mine;
      setBusy(true);
      setError("");
      try {
        const answer = await serverWizard.check(step, input);
        if (newest.current !== mine) return null;
        setCheck(answer);
        return answer;
      } catch (failure) {
        if (newest.current !== mine) return null;
        setCheck(null);
        setError(errorText(failure));
        return null;
      } finally {
        if (newest.current === mine) setBusy(false);
      }
    },
    [step],
  );

  /** What was found no longer holds, such as after the address changed. */
  const clear = useCallback(() => {
    newest.current = Math.max(0, newest.current) + 1;
    setCheck(null);
    setError("");
    setBusy(false);
  }, []);

  return { check, error, busy, run, clear };
}
