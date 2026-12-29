import { isSimpleBranch, worktreeFolderName } from "@misty/work/workspaces/worktree_names";
import { useCallback, useEffect, useMemo, useState } from "react";
import { invoke } from "@/native/invoke";
import { pathOf } from "@misty/work/project/remote_folder";

export { allowedWorkspaceRef, worktreeFolderName } from "@misty/work/workspaces/worktree_names";

export interface LinkedRepository {
  id: string;
  name: string;
  path: string;
}

export interface WorktreeInfo {
  path: string;
  branch: string | null;
  detached: boolean;
  bare: boolean;
  prunable: boolean;
  main: boolean;
}

type RepositoryState = LinkedRepository & { worktrees: WorktreeInfo[]; error?: string };

export const failureText = (error: unknown) =>
  error instanceof Error ? error.message : String(error);

export function worktreePath(parent: string, folder: string) {
  const separator = pathOf(parent).includes("\\") ? "\\" : "/";
  return parent.replace(/[\\/]+$/, "") + separator + folder;
}
// An explicit action creates an isolated checkout in an as-yet absent child directory.
// The native host checks both the repository and destination against this account's links.
export function addWorktree(
  account: string,
  repo: string,
  parent: string,
  branch: string,
  options: { newBranch?: boolean; base?: string; directory?: string } = {},
) {
  const { newBranch = true, base, directory = branch } = options;
  if (
    base &&
    (!newBranch || base.length > 160 || base.split("/").some((segment) => !isSimpleBranch(segment)))
  ) {
    throw new Error("Choose a valid starting branch or commit.");
  }
  if (
    !account ||
    !repo ||
    !parent ||
    !isSimpleBranch(directory) ||
    directory !== worktreeFolderName(branch) ||
    branch.split("/").some((part) => !isSimpleBranch(part))
  ) {
    throw new Error(
      "Choose a valid branch name using letters, numbers, dots, dashes, underscores or slashes.",
    );
  }
  const path = worktreePath(parent, directory);
  return invoke<WorktreeInfo>("host_worktree_add", {
    account,
    repo,
    path,
    branch,
    newBranch,
    base: base || null,
  });
}

/** Creates an isolated worktree directly inside `<repo>/.worktrees/<dir>` (auto-gitignored by the host). */
export function addRepoWorktree(
  account: string,
  repo: string,
  branch: string,
  options: { newBranch?: boolean; base?: string } = {},
) {
  const parent = worktreePath(repo, ".worktrees");
  return addWorktree(account, repo, parent, branch, {
    ...options,
    directory: worktreeFolderName(branch),
  }).catch((error: unknown) => {
    // A project without a commit has nothing a worktree could start from.
    if (
      !options.base &&
      /invalid reference: HEAD|not a valid object name/i.test(failureText(error))
    )
      throw new Error("Make a first commit, then start a new worktree. It begins from a commit.");
    throw error;
  });
}

export function removeWorktree(account: string, path: string, force = false) {
  return invoke<void>("host_worktree_remove", {
    account,
    path,
    force,
  });
}

/** Builds a clean git branch name from the first prompt of a worktree thread. */
export function branchNameFromPrompt(prompt: string): string {
  const words = prompt
    .toLowerCase()
    .replace(/[^a-z0-9]+/g, "-")
    .replace(/^-+|-+$/g, "")
    .slice(0, 36)
    .replace(/-+$/g, "");
  const suffix =
    typeof crypto !== "undefined" && typeof crypto.randomUUID === "function"
      ? crypto.randomUUID().slice(0, 4)
      : Math.random().toString(36).slice(2, 6);
  const slug = words || "thread";
  return `build/${slug}-${suffix}`;
}

export const listWorktrees = (account: string, repo: string) =>
  invoke<WorktreeInfo[]>("host_worktree_list", { account, repo });

export function revealWorktree(account: string, path: string) {
  return invoke<void>("project_reveal_path", { account, path });
}

export function useWorktrees(account: string, repositories: readonly LinkedRepository[]) {
  // Depend on repository contents. A refresh can supply an equivalent array.
  const listing = JSON.stringify(repositories);
  const key = JSON.stringify([account, listing]);
  const [revision, setRevision] = useState(0);
  const refresh = useCallback(() => setRevision((v) => v + 1), []);
  const [result, setResult] = useState<{
    key: string;
    rows: RepositoryState[];
    revision: number;
  }>();
  useEffect(() => {
    const inputs: LinkedRepository[] = JSON.parse(listing);
    if (!account || !inputs.length) return;
    let live = true;
    const rows: RepositoryState[] = [];
    const pending = [...inputs];
    async function readNext() {
      while (live && pending.length) {
        const repo = pending.shift()!;
        try {
          const worktrees = await listWorktrees(account, repo.path);
          rows.push({ ...repo, worktrees });
        } catch (error) {
          rows.push({ ...repo, worktrees: [], error: failureText(error) });
        }
      }
    }
    void Promise.all([readNext(), readNext()]).then(() => {
      if (!live) return;
      const order = new Map(inputs.map((r, i) => [r.id, i]));
      rows.sort((a, b) => order.get(a.id)! - order.get(b.id)!);
      setResult({ key, rows, revision });
    });
    return () => {
      live = false;
    };
  }, [account, key, listing, revision]);
  return useMemo(
    () => ({
      rows: key === result?.key ? result.rows : [],
      busy: Boolean(
        account && repositories.length && (key !== result?.key || revision !== result.revision),
      ),
      refresh,
    }),
    [key, account, repositories.length, result, revision, refresh],
  );
}
