import { getCurrentWebview } from "@tauri-apps/api/webview";
import { isAPISessionTransitioning, readAPISessionGeneration } from "@/api/client/session";
import { agentAccountId, loadRunEntry, LocalToolRejected } from "@/features/agents";
import { spaceWindow, useProfileWindowStore } from "@/features/app-windows";
import { useSpacesStore } from "@/features/spaces/list/use_spaces_store";
import { hasTauriInternals } from "@/shared/platform/tauri";

// The native host selects one standby. A window can still change owners
// between native routing, resolving the Space clients and sending a request.
export async function checkDomainOwner(
  runId: string,
  spaceId: string,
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
      "This tool needs the original Misty account, Space and window.",
    );
  const check = () => {
    const current = useProfileWindowStore.getState();
    const spaces = useSpacesStore.getState();
    if (
      !runId ||
      !account ||
      !spaceId ||
      signal.aborted ||
      lifetime.aborted ||
      generation !== readAPISessionGeneration() ||
      isAPISessionTransitioning() ||
      agentAccountId() !== account ||
      profile.id !== current.profile.id ||
      windowId !== current.windowId ||
      spaceWindow().spaceId !== spaceId ||
      spaces.referenceOnly ||
      !spaces.spaces.some((space) => space.id === spaceId)
    )
      throw rejected();
  };
  check();
  const run = await loadRunEntry(runId);
  check();
  const target = run?.toolsWindowLabel || run?.windowLabel;
  if (
    !run ||
    run.runId !== runId ||
    run.account !== account ||
    run.spaceId !== spaceId ||
    (target && target !== label)
  )
    throw rejected();
  return check;
}
