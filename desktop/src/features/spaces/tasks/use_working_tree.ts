import {
  startTransition,
  useCallback,
  useDeferredValue,
  useEffect,
  useMemo,
  useRef,
  useState,
} from "react";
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
  status?: GitRepoStatus;
  diff?: GitPatchDiff;
  staged?: GitPatchDiff["files"];
  unstaged?: GitPatchDiff["files"];
};

const MAX_CACHED_SNAPSHOTS = 12;
const snapshotCache = new Map<string, Snapshot>();

function cacheSnapshot(key: string, next: Snapshot) {
  snapshotCache.delete(key);
  snapshotCache.set(key, next);
  if (snapshotCache.size > MAX_CACHED_SNAPSHOTS) {
    const oldest = snapshotCache.keys().next();
    if (!oldest.done) snapshotCache.delete(oldest.value);
  }
}

function stillListed(snapshot: Snapshot, selection: Selection) {
  const { area, path } = selection;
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

export function useWorkingTree(
  checkout: string,
  scope: WorkingDiffScope,
  base: string,
  query: string,
) {
  const cacheKey = `${checkout}\0${scope}\0${base}`;
  const deferredQuery = useDeferredValue(query);
  const [snapshot, setSnapshot] = useState<Snapshot | undefined>(() => snapshotCache.get(cacheKey));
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
    const read = (side: WorkingDiffScope) =>
      repositoryForgeAPI.workingDiff(checkout, side, base || undefined);

    // Fetch fast git status immediately so the file list appears without waiting for full diffs.
    const statusPromise = repositoryForgeAPI.status(checkout).then((status) => {
      if (!current()) return undefined;
      startTransition(() => {
        setSnapshot((prev) => {
          const next: Snapshot = { ...prev, status };
          cacheSnapshot(cacheKey, next);
          select((sel) => (sel && stillListed(next, sel) ? sel : null));
          return next;
        });
      });
      return status;
    });

    // Yield one tick before invoking the heavier workingDiff IPC so tab switches paint first.
    const diffPromise = new Promise<void>((resolve) => setTimeout(resolve, 0)).then(() => {
      if (!current()) return undefined;
      return read(scope).then((diff) => {
        if (!current()) return undefined;
        startTransition(() => {
          setSnapshot((prev) => {
            const next: Snapshot = {
              ...prev,
              diff,
              staged: prev?.staged ?? diff.files,
              unstaged: prev?.unstaged ?? diff.files,
            };
            cacheSnapshot(cacheKey, next);
            return next;
          });
        });
        return diff;
      });
    });

    try {
      const [status, diff] = await Promise.all([statusPromise, diffPromise]);
      if (!current() || !status || !diff) return;
      const stagedPaths = new Set(status.staged.map(({ path }) => path));
      const mixed =
        scope === "all" &&
        stagedPaths.size > 0 &&
        (status.unstaged.some(({ path }) => stagedPaths.has(path)) ||
          status.untracked.some((path) => stagedPaths.has(path)));
      if (!mixed) {
        startTransition(() => {
          const next: Snapshot = { status, diff, staged: diff.files, unstaged: diff.files };
          cacheSnapshot(cacheKey, next);
          setSnapshot(next);
          select((prev) => (prev && stillListed(next, prev) ? prev : null));
        });
        return;
      }
      const [index, worktree] = await Promise.all([read("staged"), read("unstaged")]);
      if (!current()) return;
      startTransition(() => {
        const next: Snapshot = { status, diff, staged: index.files, unstaged: worktree.files };
        cacheSnapshot(cacheKey, next);
        setSnapshot(next);
        select((prev) => (prev && stillListed(next, prev) ? prev : null));
      });
    } catch (cause) {
      if (!current()) return;
      snapshotCache.delete(cacheKey);
      setSnapshot(undefined);
      setError(formatForgeError(cause, "Couldn't load repository changes."));
    } finally {
      if (current()) setLoading(false);
    }
  }, [checkout, scope, base, cacheKey]);

  useEffect(() => {
    const cached = snapshotCache.get(cacheKey);
    setSnapshot(cached);
    select((prev) => (prev && cached && stillListed(cached, prev) ? prev : null));
    void load();
    return () => {
      request.current = null;
    };
  }, [load, cacheKey]);

  useCheckoutUpdates(checkout, load);
  // A keystroke in the commit box must not rebuild every file and its stats.
  return useMemo(() => {
    const status = snapshot?.status;
    const diff = snapshot?.diff;
    const filter = getSourceControlFileFilterState(deferredQuery);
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
  }, [snapshot, deferredQuery, selected, scope, error, loading, load]);
}
