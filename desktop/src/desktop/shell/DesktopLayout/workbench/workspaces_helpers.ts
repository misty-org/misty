import { notify } from "@misty/ui";
import { invoke } from "@/native/invoke";
import { pickPaths } from "@/shared/lib/file_pick";
import { hasTauriInternals } from "@/shared/platform/tauri";
import { addLocalRepository } from "./repository_registry";
import { failureText } from "./worktrees";
import type { LocalWorkspaceEntry } from "./workspaces/catalog";
import type { WorkspaceCardInfo } from "./workspaces/workspace_cards";
import { pickWorkspaceFolder } from "./workspaces/workspace_folder";

export function canonicalWorkspacePath(path: string | undefined): string {
  if (!path) return "";
  const normalized = path.trim().replace(/\\/g, "/");
  if (!normalized || normalized === "/") return normalized;
  return normalized.replace(/\/+$/, "");
}

export function dedupeWorkspacesByPath(
  items: readonly LocalWorkspaceEntry[],
  cards: ReadonlyMap<string, WorkspaceCardInfo>,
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

export async function pickWorkspaceDirectory(
  account: string,
  scope: string,
  onRefreshTrees: () => void,
) {
  if (!hasTauriInternals()) return;
  try {
    const folder = await pickWorkspaceFolder(
      account,
      null,
      () => true,
      "Choose a workspace folder",
    );
    if (!folder) return;
    addLocalRepository(scope, { path: folder.path, isGit: Boolean(folder.git) });
    onRefreshTrees();
  } catch (error) {
    notify({ tone: "error", message: failureText(error) });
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
