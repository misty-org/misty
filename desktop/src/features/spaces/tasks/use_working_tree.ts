import {
  startTransition,
  useCallback,
  useDeferredValue,
  useEffect,
  useLayoutEffect,
  useMemo,
  useRef,
  useState,
} from "react";
import { formatForgeError } from "@misty/work/git/forge_words";
import { useCheckoutUpdates, useLiveCheckout } from "@/shared/lib/checkout_updates";
import {
  bothSidesChanged,
  stillChanged,
  workingTree,
  type ChangeSelection,
  type WorkingTreeArea,
  type WorkingTreeSnapshot as Snapshot,
} from "@misty/work/git/working_tree";
import { repositoryForgeAPI, type WorkingDiffScope } from "@/features/agents/project_repository";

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
  const [selected, select] = useState<ChangeSelection | null>(null);
  const request = useRef<symbol | null>(null);
  /** `quiet` keeps what is on screen, and its buttons, until the new state is in. */
  const load = useCallback(
    async ({ quiet = false }: { quiet?: boolean } = {}) => {
      const id = Symbol();
      request.current = id;
      const current = () => request.current === id;
      if (!quiet) {
        setLoading(true);
        setError(null);
      }
      const read = (side: WorkingDiffScope) =>
        repositoryForgeAPI.workingDiff(checkout, side, base || undefined);

      // Fetch fast git status immediately so the file list appears without waiting for full diffs.
      const statusPromise = repositoryForgeAPI.status(checkout).then((status) => {
        if (!current()) return undefined;
        startTransition(() => {
          setSnapshot((prev) => {
            const next: Snapshot = { ...prev, status };
            cacheSnapshot(cacheKey, next);
            select((sel) => (sel && stillChanged(next, sel) ? sel : null));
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
        setError(null);
        if (!bothSidesChanged(status, scope)) {
          startTransition(() => {
            const next: Snapshot = { status, diff, staged: diff.files, unstaged: diff.files };
            cacheSnapshot(cacheKey, next);
            setSnapshot(next);
            select((prev) => (prev && stillChanged(next, prev) ? prev : null));
          });
          return;
        }
        const [index, worktree] = await Promise.all([read("staged"), read("unstaged")]);
        if (!current()) return;
        startTransition(() => {
          const next: Snapshot = { status, diff, staged: index.files, unstaged: worktree.files };
          cacheSnapshot(cacheKey, next);
          setSnapshot(next);
          select((prev) => (prev && stillChanged(next, prev) ? prev : null));
        });
      } catch (cause) {
        // Git can be halfway through something. The next change reads it again.
        if (!current() || (quiet && snapshotCache.has(cacheKey))) return;
        snapshotCache.delete(cacheKey);
        setSnapshot(undefined);
        setError(formatForgeError(cause, "Couldn't load repository changes."));
      } finally {
        if (current()) setLoading(false);
      }
    },
    [checkout, scope, base, cacheKey],
  );

  useEffect(() => {
    const cached = snapshotCache.get(cacheKey);
    setSnapshot(cached);
    select((prev) => (prev && cached && stillChanged(cached, prev) ? prev : null));
    void load();
    return () => {
      request.current = null;
    };
  }, [load, cacheKey]);

  useCheckoutUpdates(checkout, load);
  const newest = useRef(load);
  useLayoutEffect(() => {
    newest.current = load;
  }, [load]);
  // Files can change faster than a large diff is read. Finish each read, then read once more.
  const live = useRef({ reading: false, again: false });
  useLiveCheckout(
    checkout,
    useCallback(() => {
      const state = live.current;
      state.again = true;
      if (state.reading) return;
      state.reading = true;
      void (async () => {
        while (state.again) {
          state.again = false;
          await newest.current({ quiet: true });
        }
        state.reading = false;
      })();
    }, []),
  );
  // A keystroke in the commit box must not rebuild every file and its stats.
  return useMemo(() => {
    const { status, diff, staged, unstaged } = snapshot ?? {};
    const { entries, files, ...tree } = workingTree(snapshot ?? {}, scope, deferredQuery);
    const listed =
      !!selected &&
      (!deferredQuery.trim() || entries[selected.area].some((e) => e.path === selected.path));
    const selection = listed ? selected : null;
    const selectedSide =
      selection?.area === "staged"
        ? staged
        : selection?.area === "base" || selection?.area === "conflicts"
          ? diff?.files
          : unstaged;
    const skipped = selection || scope === "base" ? [] : entries.conflicts;
    const skippedPaths = new Set(skipped.map((entry) => entry.path));
    const shownFiles = selection
      ? (selectedSide ?? []).filter((file) => file.path === selection.path)
      : skipped.length
        ? files.filter((file) => !skippedPaths.has(file.path))
        : files;
    function group(area: WorkingTreeArea) {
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
      ...tree,
      conflicts: entries.conflicts,
      unstaged: entries.unstaged,
      untracked: entries.untracked,
      skipped,
    };
  }, [snapshot, deferredQuery, selected, scope, error, loading, load]);
}
