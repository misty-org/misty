import { useMemo } from "react";
import { invoke } from "@tauri-apps/api/core";
import { create } from "zustand";
import { hasTauriInternals } from "@/shared/platform/tauri";

export type SyncItemState = "synced" | "syncing" | "offline_waiting" | "error";

export type SyncItemKind = "thread" | "conversation" | "document" | "draft";

export interface SyncItemRecord {
  id: string;
  kind: SyncItemKind;
  title: string;
  state: SyncItemState;
  pendingCount: number;
  lastSyncedAt?: number;
  errorMessage?: string;
  updatedAt: number;
}

export interface SyncItemMeta {
  kind?: SyncItemKind;
  title?: string;
  pendingCount?: number;
  lastSyncedAt?: number;
  errorMessage?: string;
}

export interface SyncSummary {
  state: SyncItemState;
  totalItems: number;
  unsyncedCount: number;
  pendingCount: number;
  errorCount: number;
  offlineCount: number;
  syncingCount: number;
  lastSyncedAt?: number;
  worstItem?: SyncItemRecord;
  unsyncedItems: SyncItemRecord[];
}

export const SYNC_STATE_SEVERITY: Record<SyncItemState, number> = {
  synced: 0,
  syncing: 1,
  offline_waiting: 2,
  error: 3,
};

interface FlusherEntry {
  key: string;
  itemId?: string;
  flush: () => Promise<void>;
}

const flushers = new Map<string, FlusherEntry>();

function initialOnlineState(): boolean {
  if (typeof navigator === "undefined") return true;
  return navigator.onLine !== false;
}

export function syncStateLabel(state: SyncItemState): string {
  switch (state) {
    case "error":
      return "Sync failed";
    case "offline_waiting":
      return "Waiting offline";
    case "syncing":
      return "Syncing";
    case "synced":
      return "Synced";
  }
}

export function syncKindLabel(kind: SyncItemKind): string {
  switch (kind) {
    case "thread":
      return "Thread";
    case "conversation":
      return "Chat";
    case "document":
      return "Document";
    case "draft":
      return "Draft";
  }
}

export function formatSyncTimestamp(ms: number | undefined): string {
  if (!ms || !Number.isFinite(ms)) return "Not synced yet";
  const elapsed = Date.now() - ms;
  if (elapsed < 60_000) return "Synced just now";
  const time = new Date(ms).toLocaleTimeString([], { hour: "numeric", minute: "2-digit" });
  return `Last synced at ${time}`;
}

export function isOfflineLikeError(error: unknown): boolean {
  if (typeof navigator !== "undefined" && navigator.onLine === false) return true;
  if (!error) return false;
  const status = (error as { status?: unknown }).status;
  if (typeof status === "number" && status >= 400) return false;
  const message = error instanceof Error ? error.message : typeof error === "string" ? error : "";
  return /network|failed to fetch|offline|load failed|err_internet|econnrefused|timed out/i.test(
    message,
  );
}

export function errorTextOf(error: unknown, fallback = "Could not reach Misty."): string {
  if (error instanceof Error && error.message.trim()) return error.message.trim();
  if (typeof error === "string" && error.trim()) return error.trim();
  return fallback;
}

function compareSeverity(a: SyncItemRecord, b: SyncItemRecord): number {
  const diff = SYNC_STATE_SEVERITY[b.state] - SYNC_STATE_SEVERITY[a.state];
  if (diff !== 0) return diff;
  if (b.pendingCount !== a.pendingCount) return b.pendingCount - a.pendingCount;
  return b.updatedAt - a.updatedAt;
}

/** Deterministic worst-problem-first summary: error > offline_waiting > syncing > synced. */
export function computeSyncSummary(
  items: Readonly<Record<string, SyncItemRecord>>,
  lastGlobalSyncAt?: number,
): SyncSummary {
  const list = Object.values(items);
  let state: SyncItemState = "synced";
  let pendingCount = 0;
  let errorCount = 0;
  let offlineCount = 0;
  let syncingCount = 0;
  let lastSyncedAt = lastGlobalSyncAt;
  const unsyncedItems: SyncItemRecord[] = [];

  for (const item of list) {
    if (SYNC_STATE_SEVERITY[item.state] > SYNC_STATE_SEVERITY[state]) {
      state = item.state;
    }
    if (item.lastSyncedAt && (!lastSyncedAt || item.lastSyncedAt > lastSyncedAt)) {
      lastSyncedAt = item.lastSyncedAt;
    }
    if (item.state === "error") errorCount += 1;
    else if (item.state === "offline_waiting") offlineCount += 1;
    else if (item.state === "syncing") syncingCount += 1;

    if (item.state !== "synced" || item.pendingCount > 0) {
      unsyncedItems.push(item);
      pendingCount += Math.max(item.pendingCount, item.state !== "synced" ? 1 : 0);
    }
  }

  unsyncedItems.sort(compareSeverity);

  return {
    state,
    totalItems: list.length,
    unsyncedCount: unsyncedItems.length,
    pendingCount,
    errorCount,
    offlineCount,
    syncingCount,
    lastSyncedAt,
    worstItem: unsyncedItems[0],
    unsyncedItems,
  };
}

interface SyncStatusStoreState {
  items: Record<string, SyncItemRecord>;
  networkOnline: boolean;
  lastGlobalSyncAt?: number;
  syncingAll: boolean;
  upsertItem: (entry: {
    id: string;
    kind?: SyncItemKind;
    title?: string;
    state: SyncItemState;
    pendingCount?: number;
    lastSyncedAt?: number;
    errorMessage?: string;
  }) => void;
  markSyncing: (id: string, meta?: SyncItemMeta) => void;
  markSynced: (id: string, meta?: SyncItemMeta) => void;
  markOfflineWaiting: (id: string, meta?: SyncItemMeta) => void;
  markSyncError: (id: string, errorMessage: string, meta?: SyncItemMeta) => void;
  removeItem: (id: string) => void;
  setNetworkOnline: (online: boolean) => void;
  setSyncingAll: (syncing: boolean) => void;
  clearAll: () => void;
}

export const useSyncStatusStore = create<SyncStatusStoreState>((set) => ({
  items: {},
  networkOnline: initialOnlineState(),
  lastGlobalSyncAt: undefined,
  syncingAll: false,

  upsertItem: (entry) => {
    const id = entry.id.trim();
    if (!id) return;
    const now = Date.now();
    set((current) => {
      const prev = current.items[id];
      const nextState: SyncItemState =
        entry.state === "syncing" && !current.networkOnline ? "offline_waiting" : entry.state;
      const pendingCount =
        nextState === "synced" ? 0 : Math.max(0, entry.pendingCount ?? prev?.pendingCount ?? 1);
      const next: SyncItemRecord = {
        id,
        kind: entry.kind ?? prev?.kind ?? "thread",
        title: entry.title?.trim() || prev?.title || "Untitled",
        state: nextState,
        pendingCount,
        lastSyncedAt:
          nextState === "synced"
            ? (entry.lastSyncedAt ?? now)
            : (entry.lastSyncedAt ?? prev?.lastSyncedAt),
        errorMessage:
          nextState === "error"
            ? (entry.errorMessage ?? prev?.errorMessage ?? "Could not sync changes.")
            : nextState === "offline_waiting"
              ? entry.errorMessage
              : undefined,
        updatedAt: now,
      };
      return {
        items: { ...current.items, [id]: next },
        lastGlobalSyncAt:
          nextState === "synced"
            ? Math.max(current.lastGlobalSyncAt ?? 0, next.lastSyncedAt ?? now)
            : current.lastGlobalSyncAt,
      };
    });
  },

  markSyncing: (id, meta) => {
    useSyncStatusStore.getState().upsertItem({
      id,
      kind: meta?.kind,
      title: meta?.title,
      state: "syncing",
      pendingCount: Math.max(1, meta?.pendingCount ?? 1),
    });
  },

  markSynced: (id, meta) => {
    const syncedAt = meta?.lastSyncedAt ?? Date.now();
    useSyncStatusStore.getState().upsertItem({
      id,
      kind: meta?.kind,
      title: meta?.title,
      state: "synced",
      pendingCount: 0,
      lastSyncedAt: syncedAt,
    });
  },

  markOfflineWaiting: (id, meta) => {
    useSyncStatusStore.getState().upsertItem({
      id,
      kind: meta?.kind,
      title: meta?.title,
      state: "offline_waiting",
      pendingCount: Math.max(1, meta?.pendingCount ?? 1),
      errorMessage: meta?.errorMessage,
    });
  },

  markSyncError: (id, errorMessage, meta) => {
    useSyncStatusStore.getState().upsertItem({
      id,
      kind: meta?.kind,
      title: meta?.title,
      state: "error",
      pendingCount: Math.max(1, meta?.pendingCount ?? 1),
      errorMessage,
    });
  },

  removeItem: (id) => {
    set((current) => {
      if (!Object.prototype.hasOwnProperty.call(current.items, id)) return current;
      const { [id]: _removed, ...rest } = current.items;
      return { items: rest };
    });
  },

  setNetworkOnline: (online) => {
    set((current) => {
      if (current.networkOnline === online) return current;
      const nextItems: Record<string, SyncItemRecord> = {};
      let changed = false;
      for (const [id, item] of Object.entries(current.items)) {
        if (!online && item.state === "syncing") {
          nextItems[id] = { ...item, state: "offline_waiting", updatedAt: Date.now() };
          changed = true;
        } else {
          nextItems[id] = item;
        }
      }
      return {
        networkOnline: online,
        ...(changed ? { items: nextItems } : {}),
      };
    });
  },

  setSyncingAll: (syncing) => set({ syncingAll: syncing }),

  clearAll: () => set({ items: {}, lastGlobalSyncAt: undefined, syncingAll: false }),
}));

export const syncStatusActions = {
  upsertItem: (entry: Parameters<SyncStatusStoreState["upsertItem"]>[0]) =>
    useSyncStatusStore.getState().upsertItem(entry),
  markSyncing: (id: string, meta?: SyncItemMeta) =>
    useSyncStatusStore.getState().markSyncing(id, meta),
  markSynced: (id: string, meta?: SyncItemMeta) =>
    useSyncStatusStore.getState().markSynced(id, meta),
  markOfflineWaiting: (id: string, meta?: SyncItemMeta) =>
    useSyncStatusStore.getState().markOfflineWaiting(id, meta),
  markSyncError: (id: string, errorMessage: string, meta?: SyncItemMeta) =>
    useSyncStatusStore.getState().markSyncError(id, errorMessage, meta),
  removeItem: (id: string) => useSyncStatusStore.getState().removeItem(id),
  setNetworkOnline: (online: boolean) => useSyncStatusStore.getState().setNetworkOnline(online),
  clearAll: () => useSyncStatusStore.getState().clearAll(),
};

/**
 * Registers an async flush handler (conversation uploader, drafts sync, collab doc save)
 * so "Sync now", "Retry sync", and "Sync now & close" trigger real uploads and await confirmation.
 */
export function registerSyncFlusher(
  key: string,
  flush: () => Promise<void>,
  itemId?: string,
): () => void {
  const entry: FlusherEntry = { key, itemId, flush };
  flushers.set(key, entry);
  return () => {
    if (flushers.get(key) === entry) flushers.delete(key);
  };
}

/** Reads the local native unsent-turns queue (`conversation_turns_unsent`) into sync state. */
export async function reconcileUnsentConversations(account: string): Promise<void> {
  if (!hasTauriInternals() || !account || account === "local") return;
  try {
    const unsent = await invoke<{
      conversation: string;
      title?: string;
      turns?: readonly unknown[];
    } | null>("conversation_turns_unsent", { account });
    if (!unsent?.conversation) return;
    const state = useSyncStatusStore.getState();
    const existing = state.items[unsent.conversation];
    if (existing?.state === "error") return;
    const count = Math.max(1, unsent.turns?.length ?? 1);
    const title = unsent.title?.trim() || existing?.title || "Conversation";
    if (state.networkOnline) {
      state.markSyncing(unsent.conversation, { kind: "thread", title, pendingCount: count });
    } else {
      state.markOfflineWaiting(unsent.conversation, { kind: "thread", title, pendingCount: count });
    }
  } catch {
    // Ignore when native storage is unavailable.
  }
}

/** Triggers all registered sync flushers (or targeted item + shared flushers) and reports result. */
export async function syncAllNow(itemId?: string): Promise<{ ok: boolean; error?: string }> {
  const store = useSyncStatusStore.getState();
  if (!store.networkOnline) {
    return { ok: false, error: "This computer is offline. Reconnect to finish syncing." };
  }
  store.setSyncingAll(true);
  let firstError: string | undefined;
  try {
    const targets = [...flushers.values()].filter(
      (entry) => !itemId || !entry.itemId || entry.itemId === itemId,
    );
    const results = await Promise.allSettled(targets.map((entry) => entry.flush()));
    for (const result of results) {
      if (result.status === "rejected" && !firstError) {
        firstError = errorTextOf(result.reason, "Some items could not finish syncing.");
      }
    }
  } finally {
    useSyncStatusStore.getState().setSyncingAll(false);
  }
  const summary = computeSyncSummary(useSyncStatusStore.getState().items);
  if (firstError) return { ok: false, error: firstError };
  if (itemId) {
    const item = useSyncStatusStore.getState().items[itemId];
    if (item && item.state !== "synced") {
      return {
        ok: false,
        error: item.errorMessage || "This item still has unsynced changes.",
      };
    }
    return { ok: true };
  }
  if (summary.unsyncedCount > 0) {
    return {
      ok: false,
      error:
        summary.worstItem?.errorMessage ||
        (summary.state === "offline_waiting"
          ? "This computer is offline. Changes are waiting to sync."
          : "Some changes have not finished syncing yet."),
    };
  }
  return { ok: true };
}

export function retrySyncItem(itemId: string): Promise<{ ok: boolean; error?: string }> {
  return syncAllNow(itemId);
}

export function getUnsyncedItems(): SyncItemRecord[] {
  return computeSyncSummary(useSyncStatusStore.getState().items).unsyncedItems;
}

export function hasUnsyncedWork(): boolean {
  return getUnsyncedItems().length > 0;
}

export function useSyncSummary(): SyncSummary {
  const items = useSyncStatusStore((state) => state.items);
  const lastGlobalSyncAt = useSyncStatusStore((state) => state.lastGlobalSyncAt);
  return useMemo(() => computeSyncSummary(items, lastGlobalSyncAt), [items, lastGlobalSyncAt]);
}

export function useSyncItemStatus(itemId: string | undefined): SyncItemRecord | undefined {
  return useSyncStatusStore((state) => (itemId ? state.items[itemId] : undefined));
}

// Track browser online/offline transitions once at module load.
let networkBound = false;
if (typeof window !== "undefined" && !networkBound) {
  networkBound = true;
  window.addEventListener("online", () => {
    useSyncStatusStore.getState().setNetworkOnline(true);
    if (hasUnsyncedWork()) void syncAllNow().catch(() => undefined);
  });
  window.addEventListener("offline", () => {
    useSyncStatusStore.getState().setNetworkOnline(false);
  });
}
