import { useCallback, useLayoutEffect, useMemo, useRef, useState } from "react";
import { useCheckoutUpdates } from "@/shared/lib/checkout_updates";
import type { WorkingTreeFilesProps } from "@misty/ui";
import {
  repositoryForgeAPI,
  type GitPatchDiff,
  type GitRepoStatus,
  type WorkingDiffScope,
} from "@/features/agents/project_repository";
import { formatForgeError } from "./ForgeVisuals";
import { filterSourceControlPathEntries, getSourceControlFileFilterState } from "./file_filter";

type Area = WorkingTreeFilesProps["area"];
type Selection = { area: Area; path: string };
type Snapshot = {
  status: GitRepoStatus;
  diff: GitPatchDiff;
  staged: GitPatchDiff["files"];
  unstaged: GitPatchDiff["files"];
};

// A single file can contain two different patches. HEAD vs working tree
// can even be empty after a staged edit was undone only on disk.
async function readSnapshot(
  checkout: string,
  scope: WorkingDiffScope,
  base: string,
  current: () => boolean,
): Promise<Snapshot | undefined> {
  const read = (side: WorkingDiffScope) =>
    repositoryForgeAPI.workingDiff(checkout, side, base || undefined);
  const [status, diff] = await Promise.all([repositoryForgeAPI.status(checkout), read(scope)]);
  if (!current()) return;
  const stagedPaths = new Set(status.staged.map(({ path }) => path));
  const mixed =
    scope === "all" &&
    stagedPaths.size > 0 &&
    (status.unstaged.some(({ path }) => stagedPaths.has(path)) ||
      status.untracked.some((path) => stagedPaths.has(path)));
  if (!mixed) return { status, diff, staged: diff.files, unstaged: diff.files };
  const [index, worktree] = await Promise.all([read("staged"), read("unstaged")]);
  return { status, diff, staged: index.files, unstaged: worktree.files };
}

function stillListed(snapshot: Snapshot, selection: Selection) {
  const { area, path } = selection;
  if (area === "untracked") return snapshot.status.untracked.includes(path);
  if (area === "conflicts" || area === "unstaged")
    return snapshot.status.unstaged.some(
      (entry) => entry.path === path && (entry.status === "U") === (area === "conflicts"),
    );
  const entries = area === "base" ? snapshot.diff.files : snapshot.status[area];
  return entries.some((entry) => entry.path === path);
}

export function useWorkingTree(
  checkout: string,
  scope: WorkingDiffScope,
  base: string,
  query: string,
) {
  const [snapshot, setSnapshot] = useState<Snapshot>();
  const [loading, setLoading] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [selected, select] = useState<Selection | null>(null);
  const request = useRef<symbol | null>(null);
  const load = useCallback(async () => {
    const id = Symbol();
    request.current = id;
    const current = () => request.current === id;
    setLoading(true);
    setError(null);
    try {
      const next = await readSnapshot(checkout, scope, base, current);
      if (!current() || !next) return;
      setSnapshot(next);
      select((prev) => (prev && stillListed(next, prev) ? prev : null));
    } catch (cause) {
      if (!current()) return;
      setSnapshot(undefined);
      setError(formatForgeError(cause, "Couldn't load repository changes."));
    } finally {
      if (current()) setLoading(false);
    }
  }, [checkout, scope, base]);

  useLayoutEffect(() => {
    setSnapshot(undefined);
    select(null);
    void load();
    return () => {
      request.current = null;
    };
  }, [load]);

  useCheckoutUpdates(checkout, load);
  // A keystroke in the commit box must not rebuild every file and its stats.
  return useMemo(() => {
    const status = snapshot?.status;
    const diff = snapshot?.diff;
    const filter = getSourceControlFileFilterState(query);
    const filtered = filter.tooLarge || !!filter.normalizedFilter;
    const matching = <T extends { path: string }>(entries: T[]) =>
      filterSourceControlPathEntries(entries, filter);
    const selection = selected && matching([selected]).length ? selected : null;
    const staged = scope === "unstaged" ? [] : matching(status?.staged ?? []);
    // The host maps porcelain-v2 unmerged records to U *inside unstaged*.
    // Untracked entries use the same display letter but live in another list.
    const working = scope === "staged" ? [] : matching(status?.unstaged ?? []);
    const conflicts = working.filter((entry) => entry.status === "U");
    const unstaged = working.filter((entry) => entry.status !== "U");
    const untracked =
      scope === "staged"
        ? []
        : matching((status?.untracked ?? []).map((path) => ({ path, status: "U" })));
    const filteredFiles = matching(diff?.files ?? []);
    const selectedSide =
      selection?.area === "staged"
        ? snapshot?.staged
        : selection?.area === "base" || selection?.area === "conflicts"
          ? diff?.files
          : snapshot?.unstaged;
    const skipped = selection || scope === "base" ? [] : conflicts;
    const skippedPaths = new Set(skipped.map((entry) => entry.path));
    const shownFiles = selection
      ? (selectedSide ?? []).filter((file) => file.path === selection.path)
      : skipped.length
        ? filteredFiles.filter((file) => !skippedPaths.has(file.path))
        : filteredFiles;
    const count =
      scope === "base"
        ? filteredFiles.length
        : new Set([...staged, ...working, ...untracked].map((entry) => entry.path)).size;

    const stats = (files: Snapshot["staged"] | undefined) =>
      new Map(files?.map((file) => [file.path, { added: file.added, removed: file.removed }]));
    const worktree = stats(snapshot?.unstaged);
    const index = snapshot?.staged === snapshot?.unstaged ? worktree : stats(snapshot?.staged);
    const entries = {
      base: filteredFiles,
      conflicts,
      staged: staged.map((entry) => ({ ...entry, ...index.get(entry.path) })),
      unstaged: unstaged.map((entry) => ({ ...entry, ...worktree.get(entry.path) })),
      untracked: untracked.map((entry) => ({ ...entry, ...worktree.get(entry.path) })),
    };
    function group(area: Area) {
      return {
        area,
        selected: selection?.area === area ? selection.path : null,
        onSelect: (path: string) => select({ area, path }),
        entries: entries[area],
      };
    }
    return {
      status,
      diff,
      loading,
      error,
      load,
      select,
      selection,
      group,
      shownFiles,
      count,
      filtered,
      tooLarge: filter.tooLarge,
      hasConflicts: !!status?.unstaged.some((entry) => entry.status === "U"),
      conflicts,
      unstaged,
      skipped,
      untracked,
    };
  }, [snapshot, query, selected, scope, error, loading, load]);
}
