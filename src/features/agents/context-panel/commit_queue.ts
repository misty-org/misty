import { checkoutChanged } from "@/shared/lib/checkout_updates";
import { createDeviceSettingMap } from "@/shared/lib/device_setting_map";
import { repositoryForgeAPI } from "./repository_forge_api";

export interface QueuedCommitItem {
  id: string;
  message: string;
  selection?: "all" | "staged";
  signed?: boolean;
  pushAfter?: boolean;
  createdAt: number;
  error?: string;
}

export interface CommitQueueRunResult {
  committedIds: string[];
  failedId?: string;
  error?: string;
  remaining: QueuedCommitItem[];
}

const empty: QueuedCommitItem[] = [];

export function commitQueueScope(scope: string, repoRoot: string): string {
  return JSON.stringify([scope, repoRoot]);
}

function normalizeQueue(raw: unknown): QueuedCommitItem[] | undefined {
  if (!Array.isArray(raw)) return undefined;
  const out: QueuedCommitItem[] = [];
  const seen = new Set<string>();
  for (const item of raw) {
    if (!item || typeof item !== "object") continue;
    const row = item as Partial<QueuedCommitItem>;
    if (
      typeof row.id !== "string" ||
      !row.id.trim() ||
      seen.has(row.id) ||
      typeof row.message !== "string" ||
      !row.message.trim()
    ) {
      continue;
    }
    seen.add(row.id);
    out.push({
      id: row.id.trim(),
      message: row.message.trim(),
      ...(row.selection === "all" || row.selection === "staged"
        ? { selection: row.selection }
        : {}),
      ...(row.signed === true ? { signed: true } : {}),
      ...(row.pushAfter === true ? { pushAfter: true } : {}),
      createdAt:
        typeof row.createdAt === "number" && Number.isFinite(row.createdAt) ? row.createdAt : 0,
      ...(typeof row.error === "string" && row.error.trim() ? { error: row.error.trim() } : {}),
    });
  }
  return out;
}

const storage = createDeviceSettingMap<QueuedCommitItem[]>({
  scope: "git.commit-queue.v1",
  normalize: normalizeQueue,
});

export function useCommitQueue(scope: string, repoRoot: string): QueuedCommitItem[] {
  return storage.useEntry(commitQueueScope(scope, repoRoot)) ?? empty;
}

export function getCommitQueue(scope: string, repoRoot: string): QueuedCommitItem[] {
  return storage.get(commitQueueScope(scope, repoRoot)) ?? empty;
}

export function enqueueCommit(
  scope: string,
  repoRoot: string,
  input: {
    message: string;
    selection?: "all" | "staged";
    signed?: boolean;
    pushAfter?: boolean;
  },
): QueuedCommitItem {
  const message = input.message.trim();
  if (!message) throw new Error("Write a commit message first.");
  const entry: QueuedCommitItem = {
    id: `cq-${crypto.randomUUID()}`,
    message,
    ...(input.selection ? { selection: input.selection } : {}),
    ...(input.signed ? { signed: true } : {}),
    ...(input.pushAfter ? { pushAfter: true } : {}),
    createdAt: Date.now(),
  };
  storage.set(commitQueueScope(scope, repoRoot), (prev = empty) => [...prev, entry]);
  return entry;
}

export function removeQueuedCommit(scope: string, repoRoot: string, id: string): void {
  storage.set(commitQueueScope(scope, repoRoot), (prev = empty) =>
    prev.filter((item) => item.id !== id),
  );
}

export function reorderQueuedCommit(
  scope: string,
  repoRoot: string,
  fromIndex: number,
  toIndex: number,
): void {
  storage.set(commitQueueScope(scope, repoRoot), (prev = empty) => {
    if (
      fromIndex < 0 ||
      toIndex < 0 ||
      fromIndex >= prev.length ||
      toIndex >= prev.length ||
      fromIndex === toIndex
    ) {
      return prev;
    }
    const next = [...prev];
    const [moved] = next.splice(fromIndex, 1);
    next.splice(toIndex, 0, moved);
    return next;
  });
}

export function clearCommitQueue(scope: string, repoRoot: string): void {
  storage.set(commitQueueScope(scope, repoRoot), () => empty);
}

/**
 * Executes queued commits strictly in FIFO order and stops immediately on the
 * first error so subsequent commits never apply out of order.
 */
export async function runCommitQueue(
  scope: string,
  repoRoot: string,
): Promise<CommitQueueRunResult> {
  const key = commitQueueScope(scope, repoRoot);
  const items = getCommitQueue(scope, repoRoot);
  const committedIds: string[] = [];

  for (let i = 0; i < items.length; i += 1) {
    const item = items[i];
    try {
      await repositoryForgeAPI.commitAndPush(
        repoRoot,
        item.message,
        Boolean(item.pushAfter),
        item.selection,
        item.signed,
      );
      committedIds.push(item.id);
    } catch (cause) {
      const error =
        cause instanceof Error
          ? cause.message
          : typeof cause === "string"
            ? cause
            : "Commit failed.";
      const remaining = items.slice(i).map((row, idx) => (idx === 0 ? { ...row, error } : row));
      storage.set(key, () => remaining);
      checkoutChanged(repoRoot);
      return {
        committedIds,
        failedId: item.id,
        error,
        remaining,
      };
    }
  }

  storage.set(key, () => empty);
  if (committedIds.length > 0) checkoutChanged(repoRoot);
  return { committedIds, remaining: empty };
}
