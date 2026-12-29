import { getCurrentWebview } from "@tauri-apps/api/webview";
import { isAPISessionTransitioning, readAPISessionGeneration } from "@/api/client/session";
import { agentAccountId, loadRunEntry, LocalToolRejected } from "@/features/agents";
import { useProfileWindowStore } from "@/features/app-windows";
import { hasTauriInternals } from "@/shared/platform/tauri";

// Window tools (`app.*`, `theme.*`, `preview.*`, `build.*`) belong to the signed-in owner's
// personal window rather than a single Space. Switching the bottom Space switcher must never
// break an open Build thread, and offline/no-Space sessions must keep working.
export async function checkDomainOwner(
  runId: string,
  signal: AbortSignal,
  lifetime: AbortSignal,
) {
  const account = agentAccountId();
  const generation = readAPISessionGeneration();
  const { profile, windowId } = useProfileWindowStore.getState();
  const label = hasTauriInternals() ? getCurrentWebview().label : "";
  const rejected = () =>
    new LocalToolRejected(
      "app_unavailable",
      "This tool needs the original Misty account and window.",
    );
  const check = () => {
    const current = useProfileWindowStore.getState();
    if (
      !runId ||
      signal.aborted ||
      lifetime.aborted ||
      generation !== readAPISessionGeneration() ||
      isAPISessionTransitioning() ||
      agentAccountId() !== account ||
      profile.id !== current.profile.id ||
      windowId !== current.windowId
    )
      throw rejected();
  };
  check();
  const run = await loadRunEntry(runId);
  check();
  if (run) {
    const target = run.toolsWindowLabel || run.windowLabel;
    if (
      run.runId !== runId ||
      (run.account && run.account !== account) ||
      (target && label && target !== label)
    )
      throw rejected();
  }
  return check;
}
