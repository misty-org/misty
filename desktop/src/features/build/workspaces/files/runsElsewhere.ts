import {
  followRuns,
  LONGEST_PAUSE_MS,
  pause,
  type RunListener,
} from "@misty/core/project/runFollower";
import {
  createProjectAccess,
  onHostBack,
  resolveProjectTarget,
} from "@features/agents/remote-projects";
import { agentAccountId } from "@features/agents/runEvents";
import { hostOf } from "@misty/core/project/remoteFolder";

/** Looks now and then as well, for a computer that was away too briefly to be noticed. */
async function hostBack(hostId: string, signal: AbortSignal) {
  const found = new AbortController();
  const stop = onHostBack((back) => {
    if (back === hostId) found.abort();
  });
  await pause(LONGEST_PAUSE_MS, AbortSignal.any([signal, found.signal]));
  stop();
}

/** Follows the runs in a project on another computer until the signal, or until it refuses. */
export const followRunsIn = (root: string, listener: RunListener, signal: AbortSignal) =>
  followRuns(
    createProjectAccess(resolveProjectTarget(null, agentAccountId(), root)),
    (stop) => hostBack(hostOf(root), stop),
    listener,
    signal,
  );
