// Reload only this renderer. Do not restart the native host or clear storage.
import { notify } from "@misty-ui/desktop";
import {
  isAPISessionTransitioning,
  isAPISignedOut,
  readAPIAccountId,
  readAPISessionGeneration,
} from "@/api/client/session";
import {
  flushWorkspaceRecovery,
  reloadBlocked,
  useWorkspaceRecoveryState,
  useWorkspaceStore,
  nativeWorkspaceRecoveryEnabled,
} from "@/features/app-windows";
import { hasDirtyChatEditors } from "@/features/agents/projectRepository";
import { blockIfUnsaved } from "@/features/settings";
import { hasUnsyncedWork } from "@/features/sync";
import { confirmAction } from "@/shared/lib/confirmAction";
import { hasTauriInternals } from "@/shared/platform/tauri";

let pending = false;
export async function requestRendererReload(reload = () => window.location.reload()) {
  if (pending || !hasTauriInternals()) return;
  const account = readAPIAccountId();
  const side = useWorkspaceStore.getState().side;
  const generation = readAPISessionGeneration();
  const ready = (flushed: boolean) => {
    if (
      !account ||
      isAPISessionTransitioning() ||
      isAPISignedOut() ||
      account !== readAPIAccountId() ||
      generation !== readAPISessionGeneration() ||
      side !== useWorkspaceStore.getState().side
    )
      return false;
    if (reloadBlocked() || hasDirtyChatEditors() || blockIfUnsaved()) {
      notify({ message: "Finish updates and save your changes before reloading." });
      return false;
    }
    if (nativeWorkspaceRecoveryEnabled()) {
      const state = useWorkspaceRecoveryState.getState();
      if (
        !state.usable ||
        state.accountId !== account ||
        state.issue ||
        state.saves.failed.length ||
        (flushed && state.saves.pending.length)
      ) {
        notify({ message: "Wait for workspace recovery to finish before reloading." });
        return false;
      }
    }
    return true;
  };
  if (!ready(false)) return;
  pending = true;
  try {
    if (
      !(await confirmAction(
        hasUnsyncedWork()
          ? "Some changes haven’t finished syncing. Reloading can also interrupt calls, terminals and in-progress work in this window."
          : "Reloading can interrupt calls, terminals and in-progress work in this window. Save any drafts first.",
        "Reload Misty window?",
      ))
    )
      return;
    if (!ready(false)) return;
    await flushWorkspaceRecovery();
    if (ready(true)) reload();
  } catch {
    notify({
      tone: "error",
      message: "Misty couldn’t finish saving this workspace. The window stayed open.",
    });
  } finally {
    pending = false;
  }
}
