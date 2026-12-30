import {
  getLocalRepositories,
  removeLocalRepository,
  updateLocalRepository,
} from "@/desktop/shell/DesktopLayout/build-page/repository_registry";
import { spaceWindow } from "@/features/app-windows";
import { removeLocalWorkspace, updateLocalWorkspace } from "./catalog";
import { canArchiveWorkspace } from "./files/workspace_drafts";

/**
 * Hides or deletes a workspace here, and with `repository` everything on that repository's other
 * checkouts too. Files on disk stay, and so does the repository in the person's other Spaces. A
 * workspace with unsaved edits is left alone, which says so.
 */
export function takeOffList(
  scope: string,
  how: "archive" | "delete",
  id: string | undefined,
  repository?: { id: string; checkouts: readonly { workspace?: { id: string } }[] },
  spaceId: string | null = spaceWindow().spaceId,
): boolean {
  const take = (workspace: string) => {
    if (!canArchiveWorkspace(scope, workspace)) return false;
    if (how === "delete") removeLocalWorkspace(scope, workspace);
    else updateLocalWorkspace(scope, workspace, { archived: true });
    return true;
  };
  if (id && !take(id)) return false;
  if (!repository) return true;
  for (const { workspace } of repository.checkouts)
    if (workspace && workspace.id !== id) take(workspace.id);
  const others = getLocalRepositories(scope)
    .find((item) => item.id === repository.id)
    ?.spaceIds?.filter((space) => space !== spaceId);
  if (others?.length) updateLocalRepository(scope, repository.id, { spaceIds: others });
  else removeLocalRepository(scope, repository.id);
  return true;
}
