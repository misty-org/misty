import { notify } from "@misty-ui/desktop";
import { invoke } from "@/native/invoke";
import { undoImport, type ImportSummary } from "@/native/sessionImport";
import {
  getBuildThreadsState,
  removeBuildThread,
} from "@/desktop/shell/DesktopLayout/build-page/buildThreads";
import {
  getLocalRepositories,
  normalizeRepositoryPath,
  removeLocalRepository,
  repositoryNameFromPath,
} from "@/desktop/shell/DesktopLayout/build-page/repositoryRegistry";
import { forgetSavedConversation } from "@/desktop/shell/DesktopLayout/build-page/workspaces/sessionSaving";
import { failureText } from "@/desktop/shell/DesktopLayout/build-page/worktrees";

const counted = (count: number, one: string, many: string) =>
  count === 0 ? [] : [count === 1 ? `1 ${one}` : `${count} ${many}`];

export function importSummaryText(summary: ImportSummary): string {
  return [
    ...counted(summary.chats, "chat", "chats"),
    ...counted(summary.skills, "skill", "skills"),
    ...counted(summary.instructions, "set of instructions", "sets of instructions"),
    ...counted(summary.servers, "MCP server", "MCP servers"),
  ].join(", ");
}

/** Takes back everything one import made. What was changed since stays, and the notice names it. */
export async function undoWholeImport(
  scope: string,
  account: string,
  importId: string,
): Promise<boolean> {
  try {
    const undone = await undoImport(account || undefined, importId);
    for (const id of undone.chats) {
      removeBuildThread(scope, id);
      if (account) await forgetSavedConversation(account, id).catch(() => undefined);
    }
    const left = [...undone.left];
    for (const folder of undone.folders) {
      const path = normalizeRepositoryPath(folder.path);
      const repository = getLocalRepositories(scope).find((item) => item.path === path);
      if (!repository) continue;
      if (getBuildThreadsState(scope).threads.some((item) => item.folderId === repository.id)) {
        left.push({ name: repositoryNameFromPath(path), why: "It has chats." });
        continue;
      }
      removeLocalRepository(scope, repository.id);
      if (folder.allowed && account) {
        await invoke<void>("space_folder_forget", { account, path }).catch(() => undefined);
      }
    }
    if (!left.length) {
      notify({ message: "Import undone." });
    } else if (left.length === 1) {
      notify({ message: `Import undone, except ${left[0]!.name}. ${left[0]!.why}` });
    } else {
      const names = left.slice(0, 3).map((item) => item.name);
      const more = left.length - names.length;
      notify({
        message: `Import undone. Left as they are: ${names.join(", ")}${more ? ` and ${more} more` : ""}.`,
      });
    }
    return true;
  } catch (reason) {
    notify({ tone: "error", message: failureText(reason) });
    return false;
  }
}
