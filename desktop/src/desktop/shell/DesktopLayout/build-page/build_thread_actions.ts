import { getBuildThreadsState, updateBuildThread, type BuildThreadLabel } from "./build_threads";

export function toggleBuildThreadPin(scope: string, threadId: string): void {
  const threads = getBuildThreadsState(scope).threads;
  const target = threads.find((t) => t.id === threadId);
  if (!target) return;
  if (target.pinned) {
    updateBuildThread(scope, threadId, { pinned: false, pinOrder: undefined }, false);
    return;
  }
  // The newest pin goes to the very top.
  const first = threads.reduce(
    (low, item) =>
      item.pinned && typeof item.pinOrder === "number" ? Math.min(low, item.pinOrder) : low,
    1,
  );
  updateBuildThread(scope, threadId, { pinned: true, pinOrder: first - 1 }, false);
}

export function reorderPinnedBuildThreads(scope: string, orderedIds: readonly string[]): void {
  orderedIds.forEach((id, index) => {
    updateBuildThread(scope, id, { pinned: true, pinOrder: index + 1 }, false);
  });
}

export function toggleBuildThreadLabel(
  scope: string,
  threadId: string,
  label: BuildThreadLabel,
): void {
  const target = getBuildThreadsState(scope).threads.find((t) => t.id === threadId);
  if (!target) return;
  const existing = target.labels ?? [];
  const has = existing.some((item) => item.id === label.id);
  const next = has ? existing.filter((item) => item.id !== label.id) : [...existing, label];
  updateBuildThread(scope, threadId, { labels: next.length ? next : undefined }, false);
}
