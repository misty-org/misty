import { createDeviceSettingMap } from "@/shared/lib/device_setting_map";
import { threadAPI } from "./thread_api";
import { mayStopTurn } from "./turn_stopper";
import type { AgentThreadRow } from "./thread_types";

export interface ThreadFamilyNode {
  rootId: string;
  parentId: string | null;
  childIds: string[];
  createdAt: number;
  mergedAt?: number;
  mergeSummaryId?: string;
}

export interface ThreadFamilyView {
  rootId: string;
  parentId: string | null;
  children: string[];
  siblings: string[];
  depth: number;
}

export interface ThreadWorktreeBinding {
  threadId: string;
  channelId: string;
  spaceId: string;
  worktreePath: string;
  title?: string;
  updatedAt: number;
}

export type ForceStopOutcome =
  "stopped" | "already-idle" | "unauthorized" | "unconfirmed" | "failed";

type FamilyMap = Record<string, ThreadFamilyNode>;
type CursorMap = Record<string, number>;
type WorktreeIndex = Record<string, ThreadWorktreeBinding>;

function normalizePath(raw: string): string {
  const trimmed = raw.trim();
  return trimmed.length > 1 ? trimmed.replace(/[\\/]+$/, "") : trimmed;
}

function normalizeFamilies(raw: unknown): FamilyMap | undefined {
  if (!raw || typeof raw !== "object" || Array.isArray(raw)) return undefined;
  const out: FamilyMap = {};
  for (const [id, value] of Object.entries(raw as Record<string, unknown>)) {
    if (!id || !value || typeof value !== "object") continue;
    const item = value as Partial<ThreadFamilyNode>;
    if (typeof item.rootId !== "string" || !item.rootId) continue;
    out[id] = {
      rootId: item.rootId,
      parentId: typeof item.parentId === "string" && item.parentId ? item.parentId : null,
      childIds: Array.isArray(item.childIds)
        ? [
            ...new Set(
              item.childIds.filter((c): c is string => typeof c === "string" && Boolean(c)),
            ),
          ]
        : [],
      createdAt:
        typeof item.createdAt === "number" && Number.isFinite(item.createdAt) ? item.createdAt : 0,
      ...(typeof item.mergedAt === "number" && Number.isFinite(item.mergedAt)
        ? { mergedAt: item.mergedAt }
        : {}),
      ...(typeof item.mergeSummaryId === "string" && item.mergeSummaryId
        ? { mergeSummaryId: item.mergeSummaryId }
        : {}),
    };
  }
  return out;
}

function normalizeCursors(raw: unknown): CursorMap | undefined {
  if (!raw || typeof raw !== "object" || Array.isArray(raw)) return undefined;
  const out: CursorMap = {};
  for (const [key, value] of Object.entries(raw as Record<string, unknown>)) {
    if (key && typeof value === "number" && Number.isFinite(value) && value >= 0) {
      out[key] = Math.floor(value);
    }
  }
  return out;
}

function normalizeWorktreeIndex(raw: unknown): WorktreeIndex | undefined {
  if (!raw || typeof raw !== "object" || Array.isArray(raw)) return undefined;
  const out: WorktreeIndex = {};
  for (const [threadId, value] of Object.entries(raw as Record<string, unknown>)) {
    if (!threadId || !value || typeof value !== "object") continue;
    const item = value as Partial<ThreadWorktreeBinding>;
    if (
      typeof item.channelId !== "string" ||
      typeof item.spaceId !== "string" ||
      typeof item.worktreePath !== "string" ||
      !item.worktreePath.trim()
    ) {
      continue;
    }
    out[threadId] = {
      threadId,
      channelId: item.channelId,
      spaceId: item.spaceId,
      worktreePath: normalizePath(item.worktreePath),
      ...(typeof item.title === "string" && item.title.trim() ? { title: item.title.trim() } : {}),
      updatedAt:
        typeof item.updatedAt === "number" && Number.isFinite(item.updatedAt) ? item.updatedAt : 0,
    };
  }
  return out;
}

const familyStorage = createDeviceSettingMap<FamilyMap>({
  scope: "shell.thread-families.v1",
  normalize: normalizeFamilies,
});

const cursorStorage = createDeviceSettingMap<CursorMap>({
  scope: "shell.stream-cursors.v1",
  normalize: normalizeCursors,
});

const worktreeIndexStorage = createDeviceSettingMap<WorktreeIndex>({
  scope: "shell.thread-worktree-index.v1",
  normalize: normalizeWorktreeIndex,
});

const MAX_COMMAND_CACHE = 256;
const commandCache = new Map<string, Promise<unknown>>();

export function clearCommandCache(): void {
  commandCache.clear();
}

export function dispatchCommand<T>(
  idempotencyKey: string | undefined,
  run: () => Promise<T>,
): Promise<T> {
  const key = idempotencyKey?.trim();
  if (!key) return run();
  const existing = commandCache.get(key);
  if (existing) {
    // Refresh LRU order.
    commandCache.delete(key);
    commandCache.set(key, existing);
    return existing as Promise<T>;
  }
  const promise = Promise.resolve()
    .then(run)
    .catch((error) => {
      if (commandCache.get(key) === promise) commandCache.delete(key);
      throw error;
    });
  commandCache.set(key, promise);
  if (commandCache.size > MAX_COMMAND_CACHE) {
    const oldest = commandCache.keys().next().value;
    if (oldest !== undefined) commandCache.delete(oldest);
  }
  return promise;
}

export function bindThreadWorktree(
  scope: string,
  entry: Omit<ThreadWorktreeBinding, "updatedAt"> & { updatedAt?: number },
): void {
  const worktreePath = normalizePath(entry.worktreePath);
  if (!entry.threadId || !worktreePath) return;
  worktreeIndexStorage.set(scope, (prev) => ({
    ...(prev ?? {}),
    [entry.threadId]: {
      ...entry,
      worktreePath,
      updatedAt: entry.updatedAt ?? Date.now(),
    },
  }));
}

export function unbindThreadWorktree(scope: string, threadId: string): void {
  worktreeIndexStorage.set(scope, (prev) => {
    if (!prev || !(threadId in prev)) return prev ?? {};
    const next = { ...prev };
    delete next[threadId];
    return next;
  });
}

export function worktreeForThread(
  scope: string,
  threadId: string,
): ThreadWorktreeBinding | undefined {
  return worktreeIndexStorage.get(scope)?.[threadId];
}

export function threadsForWorktree(scope: string, worktreePath: string): ThreadWorktreeBinding[] {
  const target = normalizePath(worktreePath);
  if (!target) return [];
  return Object.values(worktreeIndexStorage.get(scope) ?? {})
    .filter((entry) => entry.worktreePath === target)
    .sort((a, b) => b.updatedAt - a.updatedAt);
}

export async function launchThread(input: {
  scope: string;
  spaceId: string;
  channelId: string;
  worktreePath?: string;
  title?: string;
  reuse?: boolean;
  open?: boolean;
  initialPrompt?: string;
  idempotencyKey?: string;
  create?: typeof threadAPI.create;
  sendInitial?: (threadId: string, prompt: string) => Promise<void>;
  existingThreads?: readonly AgentThreadRow[];
}): Promise<{ thread: AgentThreadRow; reused: boolean }> {
  const createFn = input.create ?? threadAPI.create;
  let reusedThread: AgentThreadRow | undefined;

  if (input.reuse && input.existingThreads?.length) {
    const byId = new Map(input.existingThreads.map((row) => [row.id, row]));
    if (input.worktreePath) {
      const bound = threadsForWorktree(input.scope, input.worktreePath);
      for (const item of bound) {
        const candidate = byId.get(item.threadId);
        if (candidate && candidate.conversation_id === input.channelId) {
          reusedThread = candidate;
          break;
        }
      }
    }
    if (!reusedThread && input.title?.trim()) {
      const needle = input.title.trim().toLowerCase();
      reusedThread = input.existingThreads.find(
        (row) =>
          row.conversation_id === input.channelId &&
          (row.title ?? "").trim().toLowerCase() === needle,
      );
    }
  }

  const thread =
    reusedThread ??
    (await dispatchCommand(
      input.idempotencyKey ? `launch:${input.idempotencyKey}` : undefined,
      () =>
        createFn(input.spaceId, input.channelId, {
          open: input.open ?? false,
          ...(input.title?.trim() ? { title: input.title.trim() } : {}),
        }),
    ));

  if (input.worktreePath) {
    bindThreadWorktree(input.scope, {
      threadId: thread.id,
      channelId: input.channelId,
      spaceId: input.spaceId,
      worktreePath: input.worktreePath,
      title: thread.title ?? input.title,
    });
  }

  if (input.initialPrompt?.trim() && input.sendInitial) {
    const prompt = input.initialPrompt.trim();
    await dispatchCommand(
      input.idempotencyKey ? `initial:${input.idempotencyKey}:${thread.id}` : undefined,
      () => input.sendInitial!(thread.id, prompt),
    );
  }

  return { thread, reused: Boolean(reusedThread) };
}

export function registerThreadFork(scope: string, parentId: string, childId: string): void {
  if (!parentId || !childId || parentId === childId) return;
  const now = Date.now();
  familyStorage.set(scope, (prev) => {
    const map = { ...(prev ?? {}) };
    const parent = map[parentId] ?? {
      rootId: parentId,
      parentId: null,
      childIds: [],
      createdAt: now,
    };
    const childIds = parent.childIds.includes(childId)
      ? parent.childIds
      : [...parent.childIds, childId];
    map[parentId] = { ...parent, childIds };
    map[childId] = {
      rootId: parent.rootId,
      parentId,
      childIds: map[childId]?.childIds ?? [],
      createdAt: map[childId]?.createdAt ?? now,
    };
    return map;
  });
}

export function recordThreadMerge(scope: string, childId: string, mergeSummaryId?: string): void {
  familyStorage.set(scope, (prev) => {
    const existing = prev?.[childId];
    if (!existing) return prev ?? {};
    return {
      ...prev,
      [childId]: {
        ...existing,
        mergedAt: Date.now(),
        ...(mergeSummaryId ? { mergeSummaryId } : {}),
      },
    };
  });
}

export async function forkThread(input: {
  scope: string;
  spaceId: string;
  channelId: string;
  parentId: string;
  title?: string;
  open?: boolean;
  create?: typeof threadAPI.create;
}): Promise<AgentThreadRow> {
  const createFn = input.create ?? threadAPI.create;
  const child = await createFn(input.spaceId, input.channelId, {
    open: input.open ?? false,
    ...(input.title?.trim() ? { title: input.title.trim() } : {}),
  });
  registerThreadFork(input.scope, input.parentId, child.id);
  const parentWorktree = worktreeForThread(input.scope, input.parentId);
  if (parentWorktree) {
    bindThreadWorktree(input.scope, {
      threadId: child.id,
      channelId: input.channelId,
      spaceId: input.spaceId,
      worktreePath: parentWorktree.worktreePath,
      title: child.title ?? input.title,
    });
  }
  return child;
}

export function getThreadFamily(scope: string, threadId: string): ThreadFamilyView {
  const map = familyStorage.get(scope) ?? {};
  const node = map[threadId];
  if (!node) {
    return { rootId: threadId, parentId: null, children: [], siblings: [], depth: 0 };
  }
  let depth = 0;
  let cursor: string | null = node.parentId;
  const visited = new Set<string>([threadId]);
  while (cursor && !visited.has(cursor)) {
    visited.add(cursor);
    depth += 1;
    cursor = map[cursor]?.parentId ?? null;
  }
  const siblings = node.parentId
    ? (map[node.parentId]?.childIds ?? []).filter((id) => id !== threadId)
    : [];
  return {
    rootId: node.rootId,
    parentId: node.parentId,
    children: [...node.childIds],
    siblings,
    depth,
  };
}

export function createResumableCursor(scope: string, streamKey: string) {
  return {
    read: () => cursorStorage.get(scope)?.[streamKey] ?? 0,
    advance: (seq: number) => {
      if (!Number.isFinite(seq) || seq < 0) return;
      cursorStorage.set(scope, (prev) => {
        const current = prev?.[streamKey] ?? 0;
        if (seq <= current) return prev ?? {};
        return { ...(prev ?? {}), [streamKey]: Math.floor(seq) };
      });
    },
    reset: () => {
      cursorStorage.set(scope, (prev) => {
        if (!prev || !(streamKey in prev)) return prev ?? {};
        const next = { ...prev };
        delete next[streamKey];
        return next;
      });
    },
  };
}

export function subscribeOrderedStream<T extends { seq: number }>(input: {
  scope: string;
  streamKey: string;
  subscribe: (sinceSeq: number, deliver: (event: T) => void) => () => void;
  onEvent: (event: T) => void;
  onGap?: (fromSeq: number, toSeq: number) => void;
}): () => void {
  const cursor = createResumableCursor(input.scope, input.streamKey);
  let lastSeq = cursor.read();
  return input.subscribe(lastSeq, (event) => {
    if (!Number.isFinite(event.seq) || event.seq <= lastSeq) return;
    if (lastSeq > 0 && event.seq > lastSeq + 1) {
      input.onGap?.(lastSeq + 1, event.seq - 1);
    }
    lastSeq = Math.floor(event.seq);
    cursor.advance(lastSeq);
    input.onEvent(event);
  });
}

export const subscribeShell = subscribeOrderedStream;
export const subscribeThread = subscribeOrderedStream;

export async function forceStopThread(input: {
  me: string;
  thread: Pick<AgentThreadRow, "lease_user_id" | "run_sender_user_id"> | undefined;
  local: boolean;
  release?: () => Promise<void>;
  cancelLocal?: () => Promise<boolean>;
}): Promise<ForceStopOutcome> {
  if (!mayStopTurn(input.me, input.thread, input.local)) return "unauthorized";
  if (!input.local && !input.thread?.lease_user_id) return "already-idle";
  try {
    if (input.cancelLocal) {
      const confirmed = await input.cancelLocal();
      if (!confirmed) return "unconfirmed";
    }
    if (input.release) {
      await input.release();
    }
    return "stopped";
  } catch {
    return "failed";
  }
}
