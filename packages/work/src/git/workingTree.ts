import {
  workingTreeHeadings,
  type WorkingTreeArea,
  type WorkingTreeEntry,
} from "@misty-ui/shared/review";
import { filterSourceControlPathEntries, getSourceControlFileFilterState } from "./fileFilter";
import type { GitDiffFile, GitRepoStatus, WorkingDiffScope } from "./repositoryTypes";

export { workingTreeHeadings, type WorkingTreeArea, type WorkingTreeEntry };

/** A changed file where it stands. A file changed after it was staged stands in two places. */
export type ChangeSelection = { area: WorkingTreeArea; path: string };

/** What was read of a checkout. The status comes first, and the files' line counts after it. */
export type WorkingTreeSnapshot<File extends CountedFile = GitDiffFile> = {
  status?: GitRepoStatus;
  diff?: { files: File[] };
  staged?: File[];
  unstaged?: File[];
};
type CountedFile = Pick<GitDiffFile, "path" | "added" | "removed">;

/** Whether some files are staged and changed again since, so each side has to be read by itself. */
export function bothSidesChanged(status: GitRepoStatus, scope: WorkingDiffScope) {
  const staged = new Set(status.staged.map(({ path }) => path));
  return (
    scope === "all" &&
    staged.size > 0 &&
    (status.unstaged.some(({ path }) => staged.has(path)) ||
      status.untracked.some((path) => staged.has(path)))
  );
}

export function stillChanged(snapshot: WorkingTreeSnapshot, { area, path }: ChangeSelection) {
  if (area === "untracked") return snapshot.status?.untracked.includes(path) ?? false;
  if (area === "conflicts" || area === "unstaged")
    return (
      snapshot.status?.unstaged.some(
        (entry) => entry.path === path && (entry.status === "U") === (area === "conflicts"),
      ) ?? false
    );
  const entries = area === "base" ? (snapshot.diff?.files ?? []) : (snapshot.status?.[area] ?? []);
  return entries.some((entry) => entry.path === path);
}

/** A checkout's changes by where they stand, with the lines each file added and removed. */
export function workingTree<File extends CountedFile>(
  { status, diff, staged, unstaged }: WorkingTreeSnapshot<File>,
  scope: WorkingDiffScope,
  query = "",
) {
  const filter = getSourceControlFileFilterState(query);
  const matching = <T extends { path: string }>(entries: T[]) =>
    filterSourceControlPathEntries(entries, filter);
  const counts = (files?: File[]) =>
    new Map(files?.map((file) => [file.path, { added: file.added, removed: file.removed }]));
  const worktree = counts(unstaged);
  const index = staged === unstaged ? worktree : counts(staged);
  const inIndex = scope === "unstaged" ? [] : matching(status?.staged ?? []);
  // The host maps porcelain-v2 unmerged records to U *inside unstaged*.
  // Untracked entries use the same display letter but live in another list.
  const working = scope === "staged" ? [] : matching(status?.unstaged ?? []);
  const untracked =
    scope === "staged"
      ? []
      : matching((status?.untracked ?? []).map((path) => ({ path, status: "U" })));
  const files = matching(diff?.files ?? []);
  const entries: Record<WorkingTreeArea, WorkingTreeEntry[]> = {
    base: files,
    conflicts: working.filter((entry) => entry.status === "U"),
    staged: inIndex.map((entry) => ({ ...entry, ...index.get(entry.path) })),
    unstaged: working
      .filter((entry) => entry.status !== "U")
      .map((entry) => ({ ...entry, ...worktree.get(entry.path) })),
    untracked: untracked.map((entry) => ({ ...entry, ...worktree.get(entry.path) })),
  };
  return {
    entries,
    files,
    count:
      scope === "base"
        ? files.length
        : new Set([...inIndex, ...working, ...untracked].map((entry) => entry.path)).size,
    filtered: filter.tooLarge || !!filter.normalizedFilter,
    tooLarge: filter.tooLarge,
    hasConflicts: !!status?.unstaged.some((entry) => entry.status === "U"),
  };
}

/** The line shown in place of files when there are none to show. */
export function noChangesLine(
  scope: WorkingDiffScope,
  base: string,
  { tooLarge, filtered }: { tooLarge: boolean; filtered: boolean },
) {
  if (tooLarge) return "Filter is too long. Use at most 2 KB.";
  if (filtered) return "No files match this filter.";
  if (scope === "base") return `No commits ahead of ${base || "base"}.`;
  return scope === "all" ? "Working tree is clean." : `No ${scope} changes.`;
}

/** What a commit takes now: the staged files, or everything while nothing is staged. */
export function commitChoice(
  status: GitRepoStatus | undefined,
  scope: WorkingDiffScope,
  query: string,
) {
  const staged = status?.staged.length ?? 0;
  const all = !staged;
  const conflicts = !!status?.unstaged.some((entry) => entry.status === "U");
  // Files hidden by a filter or a scope are never committed without being seen.
  const hidden = !!query.trim() || scope === "base" || scope === "staged";
  const something = !!status && status.unstaged.length + status.untracked.length > 0;
  return {
    selection: all ? ("all" as const) : ("staged" as const),
    label: all ? "Commit all" : `Commit staged (${staged})`,
    pushLabel: all ? "Commit all and push" : "Commit staged and push",
    /** There is something to commit, once it has a message. */
    possible: staged > 0 || (something && !hidden),
    conflicts,
    problem: conflicts
      ? "Resolve and stage all conflicts before committing."
      : all && query.trim()
        ? "Stage the files you want to commit."
        : undefined,
  };
}

export const stagedLine = (paths: readonly string[], undo = false) =>
  `${undo ? "Unstaged" : "Staged"} ${paths.length === 1 ? paths[0] : `${paths.length} files`}.`;

/** What is asked before a file's changes are thrown away. */
export const discardWords = (path: string, untracked: boolean) =>
  untracked
    ? {
        title: "Delete untracked file?",
        what: `${path} will be permanently deleted.`,
        confirm: "Delete",
        done: `Deleted ${path}.`,
      }
    : {
        title: "Discard changes?",
        what: `Unstaged changes in ${path} will be discarded.`,
        confirm: "Discard",
        done: `Discarded changes in ${path}.`,
      };

export function committedBeforePushFailed(error: unknown): string | undefined {
  if (
    typeof error === "object" &&
    error &&
    "pushError" in error &&
    typeof error.pushError === "string"
  ) {
    return error.pushError.trim() || "The remote rejected the push.";
  }
}
