import { create } from "zustand";
import { threadFolderPull, threadFolderStatus, type ThreadFolderTarget } from "./thread_folder";
import { folderSynced } from "@/features/agents/context-panel/folder_synced";
import { findThreadPlace, useThreadStore } from "./thread_store";
import type { ThreadPlace } from "./thread_types";

export type ThreadFolderSyncPhase = "idle" | "syncing" | "pending";

export interface ThreadFolderSyncEntry {
  phase: ThreadFolderSyncPhase;
  version: number | null;
  lastSyncedAt: number | null;
  pendingPush: boolean;
}

const emptyEntry: ThreadFolderSyncEntry = {
  phase: "idle",
  version: null,
  lastSyncedAt: null,
  pendingPush: false,
};

export const useThreadFolderSync = create<{
  byThread: Record<string, ThreadFolderSyncEntry>;
}>(() => ({ byThread: {} }));

const places = new Map<string, ThreadPlace>();
const inFlight = new Map<string, Promise<void>>();
const rerun = new Set<string>();

function targetOf(place: ThreadPlace): ThreadFolderTarget {
  return {
    spaceId: place.spaceId,
    projectId: place.projectId,
    channelId: place.channelId,
    threadId: place.threadId,
  };
}

function patchEntry(threadId: string, patch: Partial<ThreadFolderSyncEntry>) {
  useThreadFolderSync.setState((state) => {
    const current = state.byThread[threadId] ?? emptyEntry;
    return {
      byThread: {
        ...state.byThread,
        [threadId]: { ...current, ...patch },
      },
    };
  });
}

export function registerThreadFolderPlace(place: ThreadPlace) {
  places.set(place.threadId, place);
}

export function noteThreadFolderPushed(threadId: string, version: number) {
  patchEntry(threadId, {
    phase: "idle",
    version,
    lastSyncedAt: Date.now(),
    pendingPush: false,
  });
  folderSynced(threadId);
}

export function noteThreadFolderPending(threadId: string) {
  patchEntry(threadId, {
    phase: "pending",
    pendingPush: true,
  });
}

export function syncThreadFolder(place: ThreadPlace): Promise<void> {
  registerThreadFolderPlace(place);
  const { threadId } = place;
  const active = inFlight.get(threadId);
  if (active) {
    rerun.add(threadId);
    return active;
  }

  patchEntry(threadId, { phase: "syncing" });

  const run = threadFolderPull(targetOf(place))
    .then((pulled) => {
      patchEntry(threadId, {
        phase: "idle",
        version: pulled.version,
        lastSyncedAt: Date.now(),
        pendingPush: false,
      });
      folderSynced(threadId);
    })
    .catch(async () => {
      const status = await threadFolderStatus(targetOf(place)).catch(() => null);
      const pending = Boolean(status?.pendingPush);
      patchEntry(threadId, {
        phase: pending ? "pending" : "idle",
        version:
          status?.localVersion ??
          useThreadFolderSync.getState().byThread[threadId]?.version ??
          null,
        pendingPush: pending,
      });
    })
    .finally(() => {
      inFlight.delete(threadId);
      if (rerun.delete(threadId)) {
        const latest = places.get(threadId) ?? findThreadPlace(threadId);
        if (latest) void syncThreadFolder(latest);
      }
    });

  inFlight.set(threadId, run);
  return run;
}

export function syncThreadById(threadId: string): Promise<void> | null {
  const place = places.get(threadId) ?? findThreadPlace(threadId);
  if (!place) return null;
  return syncThreadFolder(place);
}

export function hasThreadFolderSync(threadId: string): boolean {
  return Boolean(places.get(threadId) ?? findThreadPlace(threadId));
}

export function syncLoadedThreadsOnReconnect() {
  const loadedIds = Object.keys(useThreadStore.getState().threads);
  for (const threadId of loadedIds) {
    const place = places.get(threadId) ?? findThreadPlace(threadId);
    if (place) void syncThreadFolder(place);
  }
}

export function useThreadFolderSyncState(threadId: string): ThreadFolderSyncEntry | undefined {
  return useThreadFolderSync((state) => state.byThread[threadId]);
}

export function formatSyncTooltip(
  entry: ThreadFolderSyncEntry | undefined,
  now = Date.now(),
): string {
  if (!entry) return "Refresh folder";
  if (entry.phase === "syncing") return "Syncing folder";
  if (entry.pendingPush) return "Unsynced — refresh folder";
  if (!entry.lastSyncedAt) return "Refresh folder";
  const seconds = Math.max(0, Math.floor((now - entry.lastSyncedAt) / 1000));
  if (seconds < 45) return "Synced just now";
  const minutes = Math.floor(seconds / 60);
  if (minutes < 60) return `Synced ${minutes}m ago`;
  const hours = Math.floor(minutes / 60);
  return `Synced ${hours}h ago`;
}

export function resetThreadFolderSyncForTests() {
  places.clear();
  inFlight.clear();
  rerun.clear();
  useThreadFolderSync.setState({ byThread: {} });
}
