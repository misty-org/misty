import { decodeBody } from "./thread_body";
import type { OpenedQueueEntry } from "./thread_types";

// A server-authored deadline belongs to the reviewed step and its place in the
// queue. Keep unknown deadlines protected as well, even on an older client.
export function queuedDeadline(entry: OpenedQueueEntry) {
  const body = decodeBody<Record<string, unknown>>(entry.row.body);
  if (!body || !Object.hasOwn(body, "workflow_timeout_ms")) return undefined;
  const ms = body.workflow_timeout_ms;
  return typeof ms === "number" && Number.isInteger(ms) && ms >= 1000 && ms <= 86_400_000
    ? ms
    : null;
}

export function canMoveQueued(items: readonly OpenedQueueEntry[], from: number, to: number) {
  const origin = items[from];
  if (!origin || !items[to] || from === to) return false;
  return items
    .slice(Math.min(from, to), Math.max(from, to) + 1)
    .every(
      (item) =>
        !item.failed &&
        item.row.sender_user_id === origin.row.sender_user_id &&
        queuedDeadline(item) === undefined,
    );
}
