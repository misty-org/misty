import { notify } from "@misty/ui";
import { hasTauriInternals } from "@/shared/platform/tauri";
import { readWorkspaceFolder } from "./workspaces/workspace_folder";
import { addLocalRepository, type LocalRepositoryEntry } from "./repository_registry";
import { failureText } from "./worktrees";

export async function admitLocalFolder(account: string, scope: string, rawPath: string) {
  const path = rawPath.trim();
  if (!path) return;
  let isGit = false;
  let canonical = path;
  if (hasTauriInternals() && account) {
    try {
      const folder = await readWorkspaceFolder(account, path);
      canonical = folder.path;
      isGit = Boolean(folder.git);
    } catch (error) {
      if (failureText(error) === "That path isn't in a linked folder.") {
        notify({ message: "Use Add project, then Local folder, to let Misty open this folder." });
        return undefined;
      }
      isGit = false;
    }
  }
  return addLocalRepository(scope, { path: canonical, isGit, spaceId: null });
}
