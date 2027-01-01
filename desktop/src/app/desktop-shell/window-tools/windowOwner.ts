import { getCurrentWebview } from "@tauri-apps/api/webview";
import { isAPISessionTransitioning, readAPISessionGeneration } from "@api/client/session";
import { useProfileWindowStore } from "@app/windows";
import { agentAccountId, loadRunEntry, LocalToolRejected } from "@features/agents";

/** Who is signed in to this window, in which session. */
function owner() {
  const { profile, windowId } = useProfileWindowStore.getState();
  return JSON.stringify([agentAccountId(), readAPISessionGeneration(), profile.id, windowId]);
}

/**
 * Refuses a run that isn't of this window and the person signed in to it. Going to another Space changes neither,
 * and the tools also work signed out and offline.
 */
export async function checkWindowOwner(runId: string, cancelled: () => boolean) {
  const before = owner();
  const refuseUnless = (right: boolean) => {
    if (!right || cancelled() || isAPISessionTransitioning() || owner() !== before)
      throw new LocalToolRejected(
        "app_unavailable",
        "This tool needs the original Misty account and window.",
      );
  };
  refuseUnless(Boolean(runId));
  const run = await loadRunEntry(runId);
  const window = run?.toolsWindowLabel;
  refuseUnless(
    !run ||
      (run.runId === runId &&
        (!run.account || run.account === agentAccountId()) &&
        (!window || window === getCurrentWebview().label)),
  );
}
