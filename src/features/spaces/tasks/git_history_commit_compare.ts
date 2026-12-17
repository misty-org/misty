// Adapted from Orca source-control/sync/git-history-commit-compare.
// Copyright (c) 2026 Lovecast Inc. MIT, see NOTICE.
import type { GitCommitItem, GitPatchDiff } from "@/features/agents/project_repository";

type PendingCommitCompare = { read: Promise<GitPatchDiff>; startedAt: number };
const COMMIT_COMPARE_JOIN_WINDOW_MS = 15_000;
const cacheLimit = 4 * 1024 * 1024;

export function commitCompareKey(item: GitCommitItem, parentNumber: number): string {
  // Deepening a shallow checkout may reveal a parent for a boundary commit.
  return JSON.stringify([item.sha, item.parentIds, parentNumber]);
}

/** One mounted history owns its reads. Dispose them on refresh or navigation. */
export function createCommitCompareReads() {
  const pending = new Map<string, PendingCommitCompare>();
  const cache = new Map<string, { diff: GitPatchDiff; size: number }>();
  let total = 0;
  return function trackCommitCompare(
    compareKey: string,
    dispatch: () => Promise<GitPatchDiff>,
  ): Promise<GitPatchDiff> {
    const ready = cache.get(compareKey);
    if (ready) {
      cache.delete(compareKey);
      cache.set(compareKey, ready);
      return Promise.resolve(ready.diff);
    }
    const inFlight = pending.get(compareKey);
    if (inFlight && Date.now() - inFlight.startedAt < COMMIT_COMPARE_JOIN_WINDOW_MS) {
      return inFlight.read;
    }
    const read = dispatch().then((result) => {
      if (pending.get(compareKey)?.read === read) {
        // The viewer consumes per-file patches only. Don't keep a second copy
        // of the combined patch or keep an unbounded number of small diffs.
        const size = result.files.reduce(
          (sum, file) => sum + 2 * ((file.patch?.length ?? 0) + file.path.length) + 256,
          0,
        );
        if (size <= cacheLimit) {
          for (const [key, old] of cache) {
            if (total + size <= cacheLimit && cache.size < 16) break;
            total -= old.size;
            cache.delete(key);
          }
          cache.set(compareKey, { diff: { ...result, patch: "" }, size });
          total += size;
        }
      }
      return result;
    });
    pending.set(compareKey, { read, startedAt: Date.now() });
    const release = () => {
      if (pending.get(compareKey)?.read === read) pending.delete(compareKey);
    };
    void read.then(release, release);
    return read;
  };
}
