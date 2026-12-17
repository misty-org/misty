import { isSimpleBranch } from "@/shared/lib/worktree_branch";
import { useCallback, useEffect, useMemo, useState } from "react";
import { invoke } from "@/native/invoke";
import type { SpaceProject } from "@/features/spaces";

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

export function linkedRepositories(
  spaceId: string,
  projects: readonly SpaceProject[],
  paths: Record<string, string>,
) {
  return projects.flatMap((project) => {
    const path = Object.hasOwn(paths, project.id) ? paths[project.id]?.trim() : undefined;
    return !spaceId || !path || project.archived_at || project.space_id !== spaceId
      ? []
      : [{ id: project.id, name: project.name, path }];
  });
}

// The branch picker advertises exactly what the existing worktree action accepts.
export function allowedWorkspaceRef(value: string, mode: "base" | "existing") {
  return (
    !!value &&
    value.split("/").every(isSimpleBranch) &&
    (mode === "base" ? value.length <= 160 : isSimpleBranch(worktreeFolderName(value)))
  );
}
// Branch prefixes never become nested paths. The simple folder chosen here
// also appears in the confirmation, including for an existing branch.
export function worktreeFolderName(branch: string) {
  return branch.trim().replaceAll("/", "-");
}
export function worktreePath(parent: string, folder: string) {
  const separator = parent.includes("\\") ? "\\" : "/";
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
          const worktrees = await invoke<WorktreeInfo[]>("host_worktree_list", {
            account,
            repo: repo.path,
          });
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
