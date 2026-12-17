import type { RefObject } from "react";
import type { LatestQueueEdit } from "@/features/agents/conversations/composer/use_composer_controls_shortcuts";
import { canMoveQueued, queuedDeadline } from "./queued_deadline";
import { queueEditor } from "./queue_editor";
import { QueuedSteering } from "./QueuedSteering";
import { GuestCommentReview, type GuestComposer } from "./GuestCommentReview";
import { ThreadQueue } from "./ThreadQueue";
import { threadAPI } from "./thread_api";
import type { ThreadPeople } from "./thread_conversation";
import { claimQueued, editQueued, myId, withdrawQueued } from "./thread_runner";
import { refreshQueue, useThreadStore } from "./thread_store";
import type { OpenedQueueEntry, ThreadPlace } from "./thread_types";

function canClaimHere(entry: OpenedQueueEntry | undefined, me: string) {
  return (
    !!entry &&
    !entry.failed &&
    queuedDeadline(entry) === undefined &&
    entry.row.sender_user_id === me &&
    !entry.row.target_device_id &&
    !entry.row.host_only &&
    !entry.row.target_pinned &&
    Boolean(entry.text.trim())
  );
}

export function ThreadQueueRows({
  guest,
  place,
  running,
  people,
  canSend,
  editLatest,
  steerRun,
}: {
  guest?: GuestComposer;
  steerRun?: string;
  editLatest?: RefObject<LatestQueueEdit | null>;
  place: ThreadPlace;
  running: boolean;
  people: ThreadPeople;
  canSend: boolean;
}) {
  const queue = useThreadStore((state) => state.threads[place.threadId]?.queue);
  const change = async (entry: OpenedQueueEntry, destination?: OpenedQueueEntry) => {
    const { spaceId, channelId, threadId } = place;
    const current = useThreadStore.getState().threads[threadId];
    const own = (item: OpenedQueueEntry) =>
      item.row.sender_user_id === people.me &&
      !item.failed &&
      current?.queue.some(
        ({ row }) =>
          row.id === item.row.id &&
          row.thread_id === threadId &&
          row.position === item.row.position &&
          row.edited_at === item.row.edited_at &&
          row.revision === item.row.revision,
      );
    try {
      if (
        !canSend ||
        current?.place.spaceId !== spaceId ||
        current.place.channelId !== channelId ||
        !own(entry) ||
        (destination
          ? !own(destination) ||
            !canMoveQueued(
              current.queue,
              current.queue.findIndex((item) => item.row.id === entry.row.id),
              current.queue.findIndex((item) => item.row.id === destination.row.id),
            )
          : running ||
            current.queue[0]?.row.id !== entry.row.id ||
            !canClaimHere(current.queue[0], people.me))
      ) {
        throw new Error("The queue changed. Review it before trying again.");
      }
      if (destination) {
        await threadAPI.reorderQueued(spaceId, channelId, threadId, entry.row.id, {
          position: entry.row.position,
          destination_id: destination.row.id,
          destination_position: destination.row.position,
        });
      } else {
        await claimQueued(place, place.agentId, entry.row, entry.text);
      }
    } catch (error) {
      await refreshQueue(place).catch(() => undefined);
      throw error;
    }
    await refreshQueue(place);
  };
  return (
    <>
      {guest && canSend && <GuestCommentReview {...guest} account={people.me} place={place} />}
      <ThreadQueue
        key={JSON.stringify([place.spaceId, place.channelId, place.agentId, place.threadId])}
        {...people}
        threadId={place.threadId}
        queue={queue ?? []}
        editLatest={canSend ? editLatest : undefined}
        latestIsCurrent={(entry) =>
          canSend && entry === useThreadStore.getState().threads[place.threadId]?.queue.at(-1)
        }
        prepareEdit={(entry) => queueEditor(place, entry, people.me, myId)}
        onEdit={(entry, text, current) => editQueued(place, entry, text, current)}
        onWithdraw={(entry) => withdrawQueued(place, entry)}
        onMove={canSend ? change : undefined}
        onRunHere={canSend && !running && canClaimHere(queue?.[0], people.me) ? change : undefined}
      />
      {steerRun && running && canSend && (
        <QueuedSteering
          key={JSON.stringify([place, people.me, steerRun])}
          place={place}
          run={steerRun}
          account={people.me}
          entry={queue?.[0]}
        />
      )}
    </>
  );
}
