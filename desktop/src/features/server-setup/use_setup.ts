import { useCallback, useEffect, useState } from "react";
import { notify } from "@misty/ui";
import { errorText } from "@/shared/lib/format";
import { holdToken, type HeldToken } from "./held_token";
import type { ServerWizardProgress, ServerWizardStep } from "./server_wizard";
import {
  blankSetup,
  finishStep,
  resumeSetup,
  unfinishedSetup,
  type SetupProgress,
} from "./setup_steps";
import { useServerActionStore } from "./use_server_action_store";
import { useServerWizardStore } from "./use_server_wizard_store";

/** Where the person left off, unless an install is still going or just ended: then that page. */
function opening(saved: ServerWizardProgress[]): SetupProgress {
  const left = unfinishedSetup(saved);
  if (!left) return blankSetup();
  const { updatedAt: _saved, ...progress } = left;
  const run = useServerActionStore.getState().runs[progress.address];
  const installing = run?.action === "install" && (run.running || run.done?.ok);
  return installing ? progress : resumeSetup(progress);
}

export interface Setup {
  progress: SetupProgress;
  token: HeldToken;
  go: (step: ServerWizardStep) => void;
  finish: (step: ServerWizardStep, changes?: Parameters<typeof finishStep>[2]) => void;
}

/** One server's setup. Every step is saved as it is done, so it can be left at any time. */
export function useSetup(saved: ServerWizardProgress[]): Setup {
  const [progress, setProgress] = useState(() => opening(saved));
  const [token] = useState(holdToken);
  useEffect(() => token.forget, [token]);
  const save = useServerWizardStore((state) => state.save);
  const forget = useServerWizardStore((state) => state.forget);

  const change = useCallback(
    async (next: SetupProgress, before: SetupProgress) => {
      setProgress(next);
      try {
        // The setup moves to the new server; nothing is left to go on with on the old one.
        if (before.address && before.address !== next.address) await forget(before.address);
        await save(next);
      } catch (failure) {
        notify({
          id: "server-setup-save",
          tone: "error",
          message: `Misty couldn’t save where you are. ${errorText(failure)}`,
        });
      }
    },
    [forget, save],
  );

  return {
    progress,
    token,
    go: (step) => void change({ ...progress, step }, progress),
    finish: (step, changes) => {
      if (changes?.hostname !== undefined && changes.hostname !== progress.hostname) token.forget();
      void change(finishStep(progress, step, changes), progress);
    },
  };
}
