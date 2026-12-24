// Follows what agents do in a project on another computer. That computer is asked and no other.
import type { ProjectAccessClient } from "./project_access";
import type { ProjectRunSteps } from "./project_runs";
import { isOfflineError, RemoteProjectError } from "./remote_project_error";

/** Asking again changes nothing until the person does something about it. */
const FINAL = new Set(["unsupported", "host_outdated", "folder_not_open", "removed", "denied"]);
const FIRST_PAUSE_MS = 2_000;
export const LONGEST_PAUSE_MS = 60_000;

export interface RunListener {
  heard(steps: ProjectRunSteps["steps"]): void;
  /** Some steps can't be told anymore, so the runs under way can't be followed further. */
  missed(): void;
  /** Where to go on from after the steps so far, for a listener that comes back later. */
  reached?(cursor: string): void;
}

export function pause(ms: number, signal: AbortSignal) {
  return new Promise<void>((resolve) => {
    const timer = setTimeout(resolve, ms);
    signal.addEventListener("abort", () => (clearTimeout(timer), resolve()), { once: true });
  });
}

/** Ends when the computer refuses, or with the signal. While it is away, this waits for it. */
export async function followRuns(
  access: Pick<ProjectAccessClient, "waitForRuns">,
  /** Ends once the computer may be back. */
  back: (signal: AbortSignal) => Promise<unknown>,
  listener: RunListener,
  signal: AbortSignal,
  /** Where an earlier listener stopped. Without it, only what happens from now on is told. */
  cursor?: string,
) {
  let wait = FIRST_PAUSE_MS;
  while (!signal.aborted) {
    const asked = Date.now();
    try {
      const news = await access.waitForRuns(cursor);
      if (signal.aborted) return;
      if (news.missed) listener.missed();
      if (news.steps.length) listener.heard(news.steps);
      const idle = cursor !== undefined && !news.steps.length && Date.now() - asked < 1000;
      if (cursor !== news.cursor) listener.reached?.(news.cursor);
      cursor = news.cursor;
      wait = FIRST_PAUSE_MS;
      if (idle) await pause(FIRST_PAUSE_MS, signal);
    } catch (error) {
      if (isOfflineError(error)) await back(signal);
      else if (error instanceof RemoteProjectError && FINAL.has(error.code)) return;
      else {
        await pause(wait, signal);
        wait = Math.min(wait * 2, LONGEST_PAUSE_MS);
      }
    }
  }
}
