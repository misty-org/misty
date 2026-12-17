import { useId, useImperativeHandle, useRef, useState, type Ref } from "react";
import { ChevronDown, ChevronUp, Pencil, X } from "lucide-react";
import {
  Avatar,
  AvatarFallback,
  AvatarImage,
  Button,
  ComposerStatusRow,
  IconButton,
  WorkflowTimeLimit,
  notify,
} from "@misty/ui";
import { useAccountAvatarUrl, useRemoteDevicesStore } from "@/features/account";
import { errorText } from "@/shared/lib/format";
import { personInitials } from "@/shared/lib/person_initials";
import { personTone } from "@/shared/lib/person_tone";
import { queuedDeadline } from "./queued_deadline";
import { QueueOrderMenu } from "./QueueOrderMenu";
import { EditQueuedDialog } from "./EditQueuedDialog";
import type { QueuedEditor } from "./queued_edit_lease";
import type { OpenedQueueEntry } from "./thread_types";

const visibleCount = 3;

type PreparedEdit = { editor?: QueuedEditor; current(): boolean };

interface QueueProps {
  threadId: string;
  queue: readonly OpenedQueueEntry[];
  me: string;
  nameOf(userId: string): string;
  versionOf(userId: string): number | undefined;
  editLatest?: Ref<(field: HTMLTextAreaElement) => boolean>;
  latestIsCurrent?(entry: OpenedQueueEntry): boolean;
  prepareEdit?(entry: OpenedQueueEntry): PreparedEdit;
  onEdit(entry: OpenedQueueEntry, text: string, current?: () => boolean): Promise<unknown>;
  onWithdraw(entry: OpenedQueueEntry): Promise<unknown>;
  onMove?(entry: OpenedQueueEntry, destination: OpenedQueueEntry): Promise<unknown>;
  onRunHere?(entry: OpenedQueueEntry): Promise<unknown>;
}

function QueuedFace({ userId, name, version }: { userId: string; name: string; version?: number }) {
  const picture = useAccountAvatarUrl(userId, version ?? 0);
  return (
    <Avatar size="glyph" tone={personTone(userId || name)}>
      {picture ? <AvatarImage src={picture} alt="" /> : null}
      <AvatarFallback>{personInitials(name)}</AvatarFallback>
    </Avatar>
  );
}

// Both clients render the same queue. Only the desktop adapter supplies a local
// Run action. A different thread or account must never inherit an open edit.
export function ThreadQueue(props: QueueProps) {
  return <QueueList key={JSON.stringify([props.me, props.threadId])} {...props} />;
}

function QueueList({
  queue,
  threadId,
  me,
  nameOf,
  versionOf,
  editLatest,
  latestIsCurrent,
  prepareEdit,
  onEdit,
  onWithdraw,
  onRunHere,
  onMove,
}: QueueProps) {
  const devices = useRemoteDevicesStore((state) => state.devices);
  const listId = useId();
  const [expanded, setExpanded] = useState(false);
  const [edit, setEdit] = useState<{
    entry: OpenedQueueEntry;
    prepared?: PreparedEdit;
    trigger: HTMLButtonElement | HTMLTextAreaElement;
  }>();
  const editing = edit?.entry;
  const [pending, setPending] = useState("");
  const busy = useRef(false);
  const entries = queue.filter((entry) => entry.row.thread_id === threadId);
  // T3 QueuedRunsControl.editLatest (3230a8a3). Only the tail is eligible.
  // Never skip another sender or a failed row and edit an older message.
  useImperativeHandle(editLatest, () => (field) => {
    const entry = entries.at(-1);
    if (
      !entry ||
      !me ||
      entry.failed ||
      queuedDeadline(entry) !== undefined ||
      entry.row.sender_user_id !== me ||
      busy.current ||
      editing ||
      !latestIsCurrent?.(entry) ||
      !prepareEdit
    )
      return false;
    const prepared = prepareEdit(entry);
    if (!prepared.current()) return false;
    setExpanded(true);
    setEdit({ entry, prepared, trigger: field });
    return true;
  });
  const current =
    editing &&
    entries.find(
      (entry) =>
        entry.row.id === editing.row.id && me && entry.row.sender_user_id === me && !entry.failed,
    );
  const unavailable = !current
    ? "This message is no longer in your queue. Copy your draft before closing."
    : queuedDeadline(current) !== undefined ||
        current.text !== editing?.text ||
        current.row.edited_at !== editing.row.edited_at ||
        current.row.client_nonce !== editing.row.client_nonce ||
        current.row.created_at !== editing.row.created_at ||
        current.row.revision !== editing.row.revision
      ? "This message changed elsewhere. Copy your draft and reopen it to review."
      : undefined;
  const more = entries.length - visibleCount;
  const visible = expanded ? entries : entries.slice(0, visibleCount);
  const actOn = async (entry: OpenedQueueEntry, action: "run" | "withdraw" | OpenedQueueEntry) => {
    if (busy.current) return;
    busy.current = true;
    setPending(entry.row.id);
    try {
      if (action === "run") await onRunHere?.(entry);
      else if (action === "withdraw") await onWithdraw(entry);
      else if (onMove) {
        await onMove(entry, action);
        if (entries[visibleCount] === action) setExpanded(true);
      }
    } catch (error) {
      const reason = errorText(error);
      const message =
        action === "run"
          ? /sender_online/.test(reason)
            ? `${nameOf(entry.row.sender_user_id)}'s Misty will run it.`
            : `It couldn't start here: ${reason}`
          : reason;
      notify({ message, tone: "error" });
    } finally {
      busy.current = false;
      setPending("");
    }
  };
  return (
    <>
      {entries.length > 0 ? (
        <div className="relative flex min-w-0 flex-col">
          <span className="sr-only" aria-live="polite">
            {entries.length} queued
          </span>
          <div
            id={listId}
            role="list"
            aria-label="Queued messages"
            className="flex max-h-40 min-w-0 flex-col gap-0.5 overflow-y-auto overscroll-contain"
          >
            {visible.map((entry, index) => {
              const deadline = queuedDeadline(entry);
              const sender = entry.row.sender_user_id;
              const mine = Boolean(me && sender === me);
              const name = nameOf(sender);
              const targetId = entry.row.target_device_id;
              const target = targetId
                ? devices.find((device) => device.id === targetId)
                : undefined;
              const label =
                target && !target.online
                  ? `Waits for ${target.name || "device"} to wake`
                  : mine
                    ? "Queued"
                    : `Queued by ${name}`;
              return (
                <div
                  key={entry.row.id}
                  role="listitem"
                  aria-posinset={index + 1}
                  aria-setsize={entries.length}
                  className="shrink-0"
                >
                  <ComposerStatusRow
                    face={<QueuedFace userId={sender} name={name} version={versionOf(sender)} />}
                    label={label}
                    actions={
                      mine ? (
                        <>
                          {deadline !== undefined ? (
                            <WorkflowTimeLimit milliseconds={deadline ?? undefined} />
                          ) : null}
                          <QueueOrderMenu
                            entries={entries}
                            index={index}
                            disabled={Boolean(pending)}
                            onMove={
                              onMove ? (destination) => void actOn(entry, destination) : undefined
                            }
                            onRun={
                              onRunHere && index === 0 ? () => void actOn(entry, "run") : undefined
                            }
                          />
                          <IconButton
                            label="Edit queued message"
                            disabled={deadline !== undefined || entry.failed || Boolean(pending)}
                            onClick={(event) =>
                              setEdit({
                                entry,
                                prepared: prepareEdit?.(entry),
                                trigger: event.currentTarget,
                              })
                            }
                          >
                            <Pencil />
                          </IconButton>
                          <IconButton
                            label="Withdraw queued message"
                            disabled={Boolean(pending)}
                            onClick={() => void actOn(entry, "withdraw")}
                          >
                            <X />
                          </IconButton>
                        </>
                      ) : me &&
                        deadline === undefined &&
                        index === 0 &&
                        onRunHere &&
                        !entry.failed ? (
                        <Button
                          size="sm"
                          disabled={Boolean(pending)}
                          onClick={() => void actOn(entry, "run")}
                        >
                          Run it here
                        </Button>
                      ) : undefined
                    }
                  >
                    {entry.failed ? "This message couldn't be opened on this device." : entry.text}
                  </ComposerStatusRow>
                </div>
              );
            })}
          </div>
          {more > 0 ? (
            <Button
              variant="quiet"
              size="sm"
              iconEnd={expanded ? ChevronUp : ChevronDown}
              aria-expanded={expanded}
              aria-controls={listId}
              onClick={() => setExpanded(!expanded)}
            >
              {expanded ? "Show fewer" : `Show ${more} more`}
            </Button>
          ) : null}
        </div>
      ) : null}
      {edit && editing ? (
        <EditQueuedDialog
          key={editing.row.id}
          text={editing.text}
          body={editing.row.body}
          unavailable={unavailable}
          trigger={edit.trigger}
          editor={edit.prepared?.editor}
          onSave={async (text) => {
            if (!edit.prepared) return onEdit(editing, text);
            if (!edit.prepared.current())
              throw Error("The queue changed. Copy your draft before closing.");
            return onEdit(editing, text, edit.prepared.current);
          }}
          onClose={() => setEdit(undefined)}
        />
      ) : null}
    </>
  );
}
