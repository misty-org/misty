export interface AgentQueueEntryRow {
  revision?: string;
  id: string;
  thread_id: string;
  sender_user_id: string;
  position: number;
  body: unknown;
  client_nonce: string;
  created_at: string;
  edited_at: string | null;
  target_device_id?: string | null;
  host_only?: boolean;
  target_pinned?: boolean;
}

export interface OpenedQueueEntry {
  row: AgentQueueEntryRow;
  text: string;
  failed?: boolean;
}

// A server-authored deadline belongs to the reviewed step and its place in the
// queue. Keep unknown deadlines protected as well, even on an older client.
export function queuedDeadline(entry: OpenedQueueEntry) {
  const body = entry.row.body as Record<string, unknown> | undefined;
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
