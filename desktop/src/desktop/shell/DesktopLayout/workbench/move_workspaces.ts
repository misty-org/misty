import { create } from "zustand";
import { createDeviceSettingMap } from "@/shared/lib/device_setting_map";
import {
  addLocalRepository,
  getLocalRepositories,
  updateLocalRepository,
  type LocalRepositoryEntry,
} from "./repository_registry";
import {
  getWorkspaceCatalog,
  moveWorkspacesToSpace,
  type LocalWorkspaceEntry,
} from "./workspaces/catalog";
import { getWorkspaceFolders } from "./workspaces/workspace_folder";
import { canonicalWorkspacePath } from "./workspaces_helpers";

/** Workspaces from before they had a Space. */
export const withoutSpace = (items: readonly LocalWorkspaceEntry[]) =>
  items.filter((item) => !item.spaceId && !item.archived);

/** Misty asks where they go once. After that the sidebar only says so. */
export const askedToMove = createDeviceSettingMap<boolean>({
  scope: "shell.workspaces-moved-to-spaces.v1",
  normalize: (raw) => (raw === true ? true : undefined),
});
export const useMoveWorkspaces = create<{ open: boolean }>(() => ({ open: false }));

const within = (folder: string, path: string) => folder === path || folder.startsWith(`${path}/`);

/** Repositories from before they had a Space, not already covered by an un-spaced workspace. */
export function reposWithoutSpace(
  repos: readonly LocalRepositoryEntry[],
  workspaces: readonly LocalWorkspaceEntry[],
  folders: Readonly<Record<string, string>> | undefined,
): LocalRepositoryEntry[] {
  const covered = workspaces
    .map((item) => canonicalWorkspacePath(folders?.[item.id]))
    .filter(Boolean);
  return repos.filter((repo) => {
    if (repo.hidden || repo.spaceIds?.length) return false;
    const path = canonicalWorkspacePath(repo.path);
    return !covered.some((folder) => within(folder, path));
  });
}

/** Moves a repository's row along with the workspaces in it. */
function moveRepositories(
  scope: string,
  spaceOf: ReadonlyMap<string, string>,
  repoSpaceOf?: ReadonlyMap<string, string>,
) {
  const folders = getWorkspaceFolders(scope) ?? {};
  for (const repo of getLocalRepositories(scope)) {
    const path = canonicalWorkspacePath(repo.path);
    const explicit = repoSpaceOf?.get(repo.id);
    const spaces = [
      ...(explicit ? [explicit] : []),
      ...[...spaceOf].flatMap(([id, space]) => {
        const folder = canonicalWorkspacePath(folders[id]);
        return folder && within(folder, path) ? [space] : [];
      }),
    ];
    if (spaces.length)
      updateLocalRepository(scope, repo.id, {
        spaceIds: [...new Set([...(repo.spaceIds ?? []), ...spaces])],
      });
  }
}

/** Puts each workspace in the Space that was picked for it, and the repositories nobody opened in `rest`. */
export function moveToSpaces(
  scope: string,
  spaceOf: ReadonlyMap<string, string>,
  rest: string,
  repoSpaceOf?: ReadonlyMap<string, string>,
) {
  for (const space of new Set(spaceOf.values()))
    moveWorkspacesToSpace(
      scope,
      [...spaceOf].flatMap(([id, to]) => (to === space ? [id] : [])),
      space,
    );
  moveRepositories(scope, spaceOf, repoSpaceOf);
  for (const repo of getLocalRepositories(scope))
    if (!repo.spaceIds) updateLocalRepository(scope, repo.id, { spaceIds: [rest] });
}

/** Moves one workspace to another Space. Its folder stays where it is, and in this Space's list. */
export function moveOne(scope: string, id: string, spaceId: string) {
  const path = getWorkspaceFolders(scope)?.[id];
  const known = getWorkspaceCatalog(scope).items.some((item) => item.id === id);
  if (!known) return;
  moveWorkspacesToSpace(scope, [id], spaceId);
  if (path && getLocalRepositories(scope).some((repo) => repo.path === path))
    addLocalRepository(scope, { path, spaceId });
}
