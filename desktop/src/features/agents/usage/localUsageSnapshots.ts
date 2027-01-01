import { useSyncExternalStore } from "react";
import type { ProviderLimits } from "@features/agents/engine-config/usage";

const localSnapshotListeners = new Set<() => void>();
const localRowUpdateListeners = new Set<(row: ProviderLimits) => void>();
let localSnapshotsCache: ProviderLimits[] = [];
let localSnapshotsLoaded = false;

/** Replaces every snapshot with what this computer just read. */
export function publishLocalSnapshots(next: ProviderLimits[]) {
  localSnapshotsCache = next;
  localSnapshotsLoaded = true;
  for (const listener of localSnapshotListeners) listener();
}

/** Pushes an updated local provider snapshot (e.g. after redeeming a Codex reset) to all usage surfaces. */
export function updateLocalUsageSnapshot(row: ProviderLimits) {
  const exists = localSnapshotsCache.some((item) => item.id === row.id);
  publishLocalSnapshots(
    exists
      ? localSnapshotsCache.map((item) => (item.id === row.id ? row : item))
      : [...localSnapshotsCache, row],
  );
  for (const listener of localRowUpdateListeners) listener(row);
}

/** Reactive read of this computer's latest local usage snapshots for inline notices such as LowUsageBanner. */
export function useLocalUsageSnapshots(): { snapshots: ProviderLimits[]; loaded: boolean } {
  const snapshots = useSyncExternalStore(
    (listener) => {
      localSnapshotListeners.add(listener);
      return () => localSnapshotListeners.delete(listener);
    },
    () => localSnapshotsCache,
    () => localSnapshotsCache,
  );
  return { snapshots, loaded: localSnapshotsLoaded };
}

/** Runs when one provider's snapshot is pushed from elsewhere. Returns how to stop. */
export function onLocalUsageRow(listener: (row: ProviderLimits) => void) {
  localRowUpdateListeners.add(listener);
  return () => {
    localRowUpdateListeners.delete(listener);
  };
}
