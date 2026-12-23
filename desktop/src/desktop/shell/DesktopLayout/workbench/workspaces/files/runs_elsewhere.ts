// Follows what agents do in a project on another computer. That computer is asked and no other.
import {
  createProjectAccess,
  isOfflineError,
  onHostBack,
  RemoteProjectError,
  resolveProjectTarget,
  type ProjectRunSteps,
} from "@/features/editor";
import { agentAccountId } from "@/features/agents/run_events";
import { hostOf } from "@/shared/lib/remote_folder";

/** Asking again changes nothing until the person does something about it. */
const FINAL = new Set(["unsupported", "host_outdated", "folder_not_open", "removed", "denied"]);
const FIRST_PAUSE_MS = 2_000;
const LONGEST_PAUSE_MS = 60_000;

export interface RunListener {
  heard(steps: ProjectRunSteps["steps"]): void;
  /** Some steps can't be told anymore, so the runs under way can't be followed further. */
  missed(): void;
}

function pause(ms: number, signal: AbortSignal) {
  return new Promise<void>((resolve) => {
    const timer = setTimeout(resolve, ms);
    signal.addEventListener("abort", () => (clearTimeout(timer), resolve()), { once: true });
  });
}

/** Looks now and then as well, for a computer that was away too briefly to be noticed. */
async function hostBack(hostId: string, signal: AbortSignal) {
  const found = new AbortController();
  const stop = onHostBack((back) => {
    if (back === hostId) found.abort();
  });
  await pause(LONGEST_PAUSE_MS, AbortSignal.any([signal, found.signal]));
  stop();
}

/** Ends when the computer refuses, or with the signal. While it is away, this waits for it. */
export async function followRunsIn(root: string, listener: RunListener, signal: AbortSignal) {
  const access = createProjectAccess(resolveProjectTarget(null, agentAccountId(), root));
  let cursor: string | undefined;
  let wait = FIRST_PAUSE_MS;
  while (!signal.aborted) {
    const asked = Date.now();
    try {
      const news = await access.waitForRuns(cursor);
      if (signal.aborted) return;
      if (news.missed) listener.missed();
      if (news.steps.length) listener.heard(news.steps);
      const idle = cursor !== undefined && !news.steps.length && Date.now() - asked < 1000;
      cursor = news.cursor;
      wait = FIRST_PAUSE_MS;
      if (idle) await pause(FIRST_PAUSE_MS, signal);
    } catch (error) {
      if (isOfflineError(error)) await hostBack(hostOf(root), signal);
      else if (error instanceof RemoteProjectError && FINAL.has(error.code)) return;
      else {
        await pause(wait, signal);
        wait = Math.min(wait * 2, LONGEST_PAUSE_MS);
      }
    }
  }
}
