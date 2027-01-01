import { notify } from "@misty-ui/desktop";
import { invoke } from "@api/native/invoke";
import { pickPaths } from "@shared/lib/filePick";
import { hasTauriInternals } from "@shared/platform/tauri";
import { addLocalRepository, type LocalRepositoryEntry } from "./repositoryRegistry";
import { failureText, type WorktreeInfo } from "./worktrees";
import type { LocalWorkspaceEntry } from "./workspaces/catalog";
import { pickFolderElsewhere, pickWorkspaceFolder } from "./workspaces/workspaceFolder";

/** Where each workspace's folder is, for those that have one. */
type WorkspacePaths = ReadonlyMap<string, { path?: string }>;

export function canonicalWorkspacePath(path: string | undefined): string {
  if (!path) return "";
  const normalized = path.trim().replace(/\\/g, "/");
  if (!normalized || normalized === "/") return normalized;
  return normalized.replace(/\/+$/, "");
}

export function dedupeWorkspacesByPath(
  items: readonly LocalWorkspaceEntry[],
  cards: WorkspacePaths,
  activeId?: string,
): LocalWorkspaceEntry[] {
  const activeItems = items.filter((item) => !item.archived);
  const byPath = new Map<string, LocalWorkspaceEntry>();
  const pathless: LocalWorkspaceEntry[] = [];
  for (const item of activeItems) {
    const key = canonicalWorkspacePath(cards.get(item.id)?.path);
    if (!key) {
      pathless.push(item);
      continue;
    }
    const existing = byPath.get(key);
    if (!existing) {
      byPath.set(key, item);
      continue;
    }
    if (item.id === activeId) {
      byPath.set(key, item);
    } else if (existing.id !== activeId && item.lastActivityAt > existing.lastActivityAt) {
      byPath.set(key, item);
    }
  }
  const winners = new Set([...byPath.values()].map((item) => item.id));
  const pathlessIds = new Set(pathless.map((item) => item.id));
  return activeItems.filter((item) => winners.has(item.id) || pathlessIds.has(item.id));
}

/**
 * The workspaces under the repository and checkout they open. A repository added twice shows once,
 * pinned ones first, and the workspaces in none of them come after.
 */
export function arrangeWorkspaces({
  repos,
  trees,
  items,
  cards,
  activeId,
}: {
  repos: readonly LocalRepositoryEntry[];
  trees: readonly { id: string; worktrees: WorktreeInfo[] }[];
  items: readonly LocalWorkspaceEntry[];
  cards: WorkspacePaths;
  activeId?: string;
}) {
  const workspaces = dedupeWorkspacesByPath(items, cards, activeId);
  const byPath = new Map<string, LocalWorkspaceEntry>();
  for (const entry of workspaces) {
    const key = canonicalWorkspacePath(cards.get(entry.id)?.path);
    if (key) byPath.set(key, entry);
  }
  const placed = new Set<string>();
  const at = (path: string) => {
    const found = byPath.get(canonicalWorkspacePath(path));
    if (found) placed.add(found.id);
    return found;
  };
  const treesOf = new Map(trees.map((row) => [row.id, row.worktrees]));
  const seen = new Set<string>();
  const repositories = repos
    .filter((repo) => !repo.hidden)
    .sort((a, b) => Number(!!b.pinned) - Number(!!a.pinned) || a.name.localeCompare(b.name))
    .filter((repo) => {
      const key = canonicalWorkspacePath(repo.path);
      if (key && seen.has(key)) return false;
      seen.add(key);
      return true;
    })
    .map((repo) => ({
      repo,
      workspace: at(repo.path),
      checkouts: (repo.isGit ? (treesOf.get(repo.id) ?? []) : []).map((tree) => ({
        tree,
        workspace: at(tree.path),
      })),
    }));
  return { repositories, others: workspaces.filter((entry) => !placed.has(entry.id)) };
}

/** Build is personal across all Spaces, so every added folder stays visible regardless of Space. */
export function repositoriesIn(
  repos: readonly LocalRepositoryEntry[],
  _items: readonly LocalWorkspaceEntry[],
  _folders: Readonly<Record<string, string>> | undefined,
  _spaceId: string | null,
): LocalRepositoryEntry[] {
  return [...repos];
}

/** The workspace that opens a folder already, or the archived one that did. */
export function workspaceAt(
  items: readonly LocalWorkspaceEntry[],
  folders: Readonly<Record<string, string>> | undefined,
  path: string,
) {
  const key = canonicalWorkspacePath(path);
  const found = key
    ? items.filter((item) => canonicalWorkspacePath(folders?.[item.id]) === key)
    : [];
  return found.find((item) => !item.archived) ?? found[0];
}

export async function pickWorkspaceDirectory(
  account: string,
  scope: string,
  onRefreshTrees: () => void,
  elsewhere = false,
): Promise<LocalRepositoryEntry | undefined> {
  if (!hasTauriInternals()) return undefined;
  try {
    const folder = elsewhere
      ? await pickFolderElsewhere(account, () => true)
      : await pickWorkspaceFolder(account, null, () => true, "Choose a folder");
    if (!folder) return undefined;
    const added = addLocalRepository(scope, {
      path: folder.path,
      isGit: Boolean(folder.git),
      spaceId: null,
    });
    onRefreshTrees();
    return added;
  } catch (error) {
    notify({ tone: "error", message: failureText(error) });
    return undefined;
  }
}

export async function discoverNestedRepos(scope: string, onRefreshTrees: () => void) {
  if (!hasTauriInternals()) return;
  try {
    const [root] = await pickPaths({
      folders: true,
      title: "Choose a folder to scan for Git repositories",
    });
    if (!root) return;
    const found = await invoke<Array<{ absolute_path: string; name?: string }>>(
      "repository_discover_repos",
      { root },
    );
    let added = 0;
    for (const item of found ?? []) {
      if (item?.absolute_path) {
        addLocalRepository(scope, { path: item.absolute_path, name: item.name, isGit: true });
        added += 1;
      }
    }
    onRefreshTrees();
    notify({
      message: added
        ? `Added ${added} discovered ${added === 1 ? "repository" : "repositories"}.`
        : "No Git repositories found inside that folder.",
    });
  } catch (error) {
    notify({ tone: "error", message: failureText(error) });
  }
}
