// Desktop adapter for Orca's structured-agent-session-queued-edit-lease.
// Bind the dialog to the message that opened it, across queue refreshes.
import { isAPISessionTransitioning, readAPISessionGeneration } from "@/api/client/session";
import { threadAPI } from "./thread_api";
import { personBody } from "./thread_body";
import { refreshQueue, useThreadStore } from "./thread_store";
import type { OpenedQueueEntry, ThreadPlace } from "./thread_types";
import type { QueuedEditor } from "./queued_edit_lease";

export function queueEditor(
  place: ThreadPlace,
  entry: OpenedQueueEntry,
  me: string,
  currentUser: () => string,
): { current(): boolean; editor?: QueuedEditor } {
  const { spaceId, channelId, threadId } = place;
  const { id, revision, client_nonce, created_at, edited_at } = entry.row;
  const originalBody = JSON.stringify(entry.row.body);
  const owner = readAPISessionGeneration();
  const session = () =>
    !!me &&
    currentUser() === me &&
    owner === readAPISessionGeneration() &&
    !isAPISessionTransitioning();
  const current = (): boolean => {
    const active = useThreadStore.getState().threads[threadId];
    const row = active?.queue.find((item) => item.row.id === id);
    return (
      session() &&
      (revision === undefined || (typeof revision === "string" && !!revision)) &&
      !entry.failed &&
      entry.row.thread_id === threadId &&
      entry.row.sender_user_id === me &&
      active?.place.spaceId === spaceId &&
      active.place.channelId === channelId &&
      active.place.threadId === threadId &&
      active.place.projectId === place.projectId &&
      active.place.agentId === place.agentId &&
      !!row &&
      !row.failed &&
      row.row.thread_id === threadId &&
      row.row.sender_user_id === me &&
      row.row.client_nonce === client_nonce &&
      row.row.created_at === created_at &&
      row.row.edited_at === edited_at &&
      row.row.revision === revision &&
      JSON.stringify(row.row.body) === originalBody &&
      row.text === entry.text
    );
  };
  // Older servers have no edit token. Keep their original wire format, but
  // apply the same ownership and message checks before the legacy PATCH.
  if (revision === undefined) return { current };
  const editor: QueuedEditor = {
    revision,
    async request(input) {
      if (
        input.expected_revision !== revision ||
        (input.action === "release" ? !session() : !current())
      )
        return { status: "changed" };
      const result = await threadAPI.holdQueuedEdit(
        spaceId,
        channelId,
        threadId,
        id,
        input,
        input.action === "release" ? session : current,
      );
      return input.action === "release" || current() ? result : { status: "changed" };
    },
    async save(text, stamp) {
      if (!current() || stamp.expected_revision !== revision) throw Error("The queue changed.");
      await threadAPI.editQueued(
        spaceId,
        channelId,
        threadId,
        id,
        {
          body: personBody(text, entry.row.body),
          ...stamp,
        },
        current,
      );
      if (session()) await refreshQueue(place);
    },
  };
  return { current, editor };
}
