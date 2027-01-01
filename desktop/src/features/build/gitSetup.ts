import { invoke } from "@api/native/invoke";
import { notify } from "@misty-ui/desktop";
import { parseRemoteFolder } from "@misty/core/project/remoteFolder";
import { checkoutChanged } from "@shared/lib/checkoutUpdates";
import { hasTauriInternals } from "@shared/platform/tauri";
import { failureText } from "./worktrees";

/** Git is set up only in a folder on this computer. */
export const canInitializeGit = (folder: string) =>
  hasTauriInternals() && !parseRemoteFolder(folder);

export async function initializeGit(account: string, folder: string) {
  try {
    await invoke<void>("repository_init", { account, folder });
    checkoutChanged(folder);
  } catch (error) {
    notify({ tone: "error", message: failureText(error) });
  }
}
