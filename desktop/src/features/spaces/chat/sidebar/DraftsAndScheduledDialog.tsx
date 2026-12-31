import { useCallback, useEffect, useMemo, useState } from "react";
import { AlarmClock, Clock, FileEdit, Pencil, Send, Trash2 } from "lucide-react";
import {
  Badge,
  Button,
  DateTimeField,
  Dialog,
  DialogBody,
  DialogContent,
  DialogHeader,
  DialogTitle,
  EmptyState,
  Field,
  PaneLoading,
  Segment,
  SegmentTrack,
  Surface,
  Text,
  Textarea,
  notify,
} from "@misty-ui/desktop";
import { spacesAPI } from "@/features/spaces/api/api";
import type { SpaceConversation } from "@/features/spaces/api/dto/entities";
import type { MessageReminder, ScheduledMessage } from "@misty/work/spaces/dueJobsApi";
import { spaceReadEvent, spacesResyncEvent } from "@/features/spaces/list/spacesResync";
import {
  clearSpaceChatDraft,
  restoreSpaceChatDraft,
  useSpaceChatDraftList,
} from "@/features/spaces/chat/composer/useSpaceChatDraft";
import {
  conversationPath,
  spaceChatPath,
  spaceThreadPath,
} from "@/features/spaces/chat/chatRoute";
import { spansToText } from "@/features/spaces/chat/components/messageText";
import { conversationName } from "./conversationGroups";

const dateTimeFmt = new Intl.DateTimeFormat(undefined, {
  month: "short",
  day: "numeric",
  hour: "numeric",
  minute: "2-digit",
});

export function DraftsAndScheduledDialog({
  spaceId,
  generalName,
  conversations,
  currentUserId,
  open,
  onOpenChange,
  onNavigate,
}: {
  spaceId: string;
  generalName: string;
  conversations: SpaceConversation[];
  currentUserId?: string;
  open: boolean;
  onOpenChange: (open: boolean) => void;
  onNavigate: (path: string) => void;
}) {
  const [tab, setTab] = useState<"all" | "drafts" | "scheduled" | "reminders">("all");
  const [scheduled, setScheduled] = useState<ScheduledMessage[]>([]);
  const [reminders, setReminders] = useState<MessageReminder[]>([]);
  const [loading, setLoading] = useState(false);
  const [editingId, setEditingId] = useState("");
  const [editText, setEditText] = useState("");
  const [editSendAt, setEditSendAt] = useState<number | null>(null);
  const [savingEdit, setSavingEdit] = useState(false);
  const drafts = useSpaceChatDraftList(spaceId);

  const convById = useMemo(
    () => new Map(conversations.map((item) => [item.id, item])),
    [conversations],
  );

  const placeLabel = (conversationId?: string) => {
    if (!conversationId) return `#${generalName || "general"}`;
    if (conversationId.startsWith("thread:")) return "Thread reply";
    const conv = convById.get(conversationId);
    if (!conv) return "Channel";
    return conv.audience === "direct" || conv.audience === "group"
      ? conversationName(conv, currentUserId)
      : `#${conv.title}`;
  };

  const load = useCallback(async () => {
    setLoading(true);
    try {
      const [schedRes, remRes] = await Promise.all([
        spacesAPI.scheduledMessages(spaceId),
        spacesAPI.reminders(),
      ]);
      setScheduled(schedRes);
      setReminders(remRes.filter((item) => item.space_id === spaceId));
    } catch {
      // keep existing state when offline
    } finally {
      setLoading(false);
    }
  }, [spaceId]);

  useEffect(() => {
    if (!open) return;
    void load();
    const onRefresh = (event: Event) => {
      const detail = (event as CustomEvent<{ event?: { type?: string } }>).detail;
      const type = detail?.event?.type;
      if (
        !type ||
        type === "read.scheduled_updated" ||
        type === "read.reminder_updated" ||
        type === "read.reminder_fired"
      ) {
        void load();
      }
    };
    window.addEventListener(spaceReadEvent, onRefresh);
    window.addEventListener(spacesResyncEvent, onRefresh);
    return () => {
      window.removeEventListener(spaceReadEvent, onRefresh);
      window.removeEventListener(spacesResyncEvent, onRefresh);
    };
  }, [open, load]);

  const sendNow = async (item: ScheduledMessage) => {
    try {
      await spacesAPI.sendScheduledMessageNow(item.id);
      setScheduled((current) => current.filter((row) => row.id !== item.id));
      notify({ message: "Message sent." });
    } catch (error) {
      notify({
        message: error instanceof Error ? error.message : "Could not send message right now.",
        tone: "error",
      });
      void load();
    }
  };

  const deleteScheduled = async (item: ScheduledMessage) => {
    try {
      await spacesAPI.deleteScheduledMessage(item.id);
      setScheduled((current) => current.filter((row) => row.id !== item.id));
      notify({
        message: "Scheduled message removed.",
        action: {
          label: "Undo",
          onSelect: () => {
            void spacesAPI
              .scheduleMessage({
                space_id: item.space_id,
                conversation_id: item.conversation_id,
                thread_root_id: item.thread_root_id,
                content: item.content,
                artifact_ids: item.artifact_ids,
                attachment_ids: item.attachment_ids,
                reply_to_message_id: item.reply_to_message_id,
                silent: item.silent,
                send_at: item.send_at,
              })
              .then(() => void load())
              .catch(() => undefined);
          },
        },
      });
    } catch {
      notify({ message: "Could not remove scheduled message.", tone: "error" });
    }
  };

  const beginEditScheduled = (item: ScheduledMessage) => {
    setEditingId(item.id);
    setEditText(spansToText(item.content));
    setEditSendAt(new Date(item.send_at).getTime());
  };

  const saveEditScheduled = async (item: ScheduledMessage) => {
    const trimmed = editText.trim();
    if (!trimmed || !editSendAt || savingEdit) return;
    setSavingEdit(true);
    try {
      const updated = await spacesAPI.updateScheduledMessage(item.id, {
        content: [{ type: "text", text: trimmed }],
        send_at: new Date(editSendAt).toISOString(),
      });
      setScheduled((current) => current.map((row) => (row.id === updated.id ? updated : row)));
      setEditingId("");
      notify({ message: "Scheduled message updated." });
    } catch (error) {
      notify({
        message: error instanceof Error ? error.message : "Could not update scheduled message.",
        tone: "error",
      });
    } finally {
      setSavingEdit(false);
    }
  };

  const deleteReminder = async (item: MessageReminder) => {
    try {
      await spacesAPI.deleteReminder(item.id);
      setReminders((current) => current.filter((row) => row.id !== item.id));
      notify({ message: "Reminder removed." });
    } catch {
      notify({ message: "Could not remove reminder.", tone: "error" });
    }
  };

  const showDrafts = tab === "all" || tab === "drafts";
  const showScheduled = tab === "all" || tab === "scheduled";
  const showReminders = tab === "all" || tab === "reminders";
  const isEmpty =
    (!showDrafts || drafts.length === 0) &&
    (!showScheduled || scheduled.length === 0) &&
    (!showReminders || reminders.length === 0);

  return (
    <Dialog open={open} onOpenChange={onOpenChange}>
      <DialogContent size="md">
        <DialogHeader>
          <DialogTitle>Drafts and scheduled</DialogTitle>
        </DialogHeader>
        <DialogBody className="flex max-h-120 flex-col gap-3">
          <SegmentTrack role="tablist" aria-label="List filter">
            <Segment role="tab" aria-selected={tab === "all"} onClick={() => setTab("all")}>
              All
            </Segment>
            <Segment role="tab" aria-selected={tab === "drafts"} onClick={() => setTab("drafts")}>
              {`Drafts (${drafts.length})`}
            </Segment>
            <Segment
              role="tab"
              aria-selected={tab === "scheduled"}
              onClick={() => setTab("scheduled")}
            >
              {`Scheduled (${scheduled.length})`}
            </Segment>
            <Segment
              role="tab"
              aria-selected={tab === "reminders"}
              onClick={() => setTab("reminders")}
            >
              {`Reminders (${reminders.length})`}
            </Segment>
          </SegmentTrack>

          <div className="misty-scrollbar-flush flex min-h-0 flex-1 flex-col gap-2.5 overflow-y-auto">
            {loading && scheduled.length === 0 && reminders.length === 0 ? (
              <PaneLoading label="Loading scheduled items" inline />
            ) : isEmpty ? (
              <EmptyState inline icon={Clock} title="Nothing waiting here" />
            ) : (
              <>
                {showDrafts
                  ? drafts.map((draft) => (
                      <Surface
                        key={`${draft.spaceId}:${draft.conversationId}`}
                        tone="card"
                        radius="md"
                        className="flex flex-col gap-2 p-3"
                      >
                        <div className="flex items-center justify-between gap-2">
                          <div className="flex items-center gap-2">
                            <FileEdit aria-hidden="true" />
                            <Text size="control" weight="semibold" tone="bright">
                              {placeLabel(draft.conversationId)}
                            </Text>
                            <Badge>Draft</Badge>
                          </div>
                          <div className="flex items-center gap-1">
                            <Button
                              type="button"
                              variant="secondary"
                              onClick={() => {
                                onOpenChange(false);
                                if (draft.conversationId.startsWith("thread:")) {
                                  const rootId = draft.conversationId.slice("thread:".length);
                                  onNavigate(spaceThreadPath(spaceId, "", rootId));
                                } else if (draft.conversationId) {
                                  onNavigate(
                                    conversationPath(spaceId, { id: draft.conversationId }),
                                  );
                                } else {
                                  onNavigate(spaceChatPath(spaceId));
                                }
                              }}
                            >
                              Open
                            </Button>
                            <Button
                              type="button"
                              variant="quiet"
                              icon={Trash2}
                              onClick={() => {
                                const prev = clearSpaceChatDraft(
                                  draft.spaceId,
                                  draft.conversationId,
                                );
                                notify({
                                  message: "Draft deleted.",
                                  action: prev
                                    ? {
                                        label: "Undo",
                                        onSelect: () =>
                                          restoreSpaceChatDraft(
                                            draft.spaceId,
                                            draft.conversationId,
                                            prev,
                                          ),
                                      }
                                    : undefined,
                                });
                              }}
                            >
                              Delete
                            </Button>
                          </div>
                        </div>
                        <Text size="meta" tone="muted" wrap className="whitespace-pre-wrap">
                          {draft.text || `${draft.attachmentCount} attachment(s)`}
                        </Text>
                      </Surface>
                    ))
                  : null}

                {showScheduled
                  ? scheduled.map((item) => {
                      const isEditing = editingId === item.id;
                      return (
                        <Surface
                          key={item.id}
                          tone="card"
                          radius="md"
                          className="flex flex-col gap-2 p-3"
                        >
                          <div className="flex items-center justify-between gap-2">
                            <div className="flex items-center gap-2">
                              <Clock aria-hidden="true" />
                              <Text size="control" weight="semibold" tone="bright">
                                {placeLabel(item.conversation_id)}
                              </Text>
                              <Badge tone={item.status === "failed" ? "red" : "blue"}>
                                {item.status === "failed"
                                  ? "Could not send"
                                  : dateTimeFmt.format(new Date(item.send_at))}
                              </Badge>
                            </div>
                            {!isEditing ? (
                              <div className="flex items-center gap-1">
                                <Button
                                  type="button"
                                  variant="quiet"
                                  icon={Pencil}
                                  onClick={() => beginEditScheduled(item)}
                                >
                                  Edit
                                </Button>
                                <Button
                                  type="button"
                                  variant="secondary"
                                  icon={Send}
                                  onClick={() => void sendNow(item)}
                                >
                                  Send now
                                </Button>
                                <Button
                                  type="button"
                                  variant="quiet"
                                  icon={Trash2}
                                  onClick={() => void deleteScheduled(item)}
                                >
                                  Delete
                                </Button>
                              </div>
                            ) : null}
                          </div>
                          {item.error_text ? (
                            <Text size="meta" tone="failed">
                              {item.error_text}
                            </Text>
                          ) : null}
                          {isEditing ? (
                            <div className="flex flex-col gap-2">
                              <Textarea
                                value={editText}
                                onChange={(event) => setEditText(event.target.value)}
                                rows={3}
                                autoFocus
                              />
                              <Field label="Send at">
                                <DateTimeField value={editSendAt} onChange={setEditSendAt} />
                              </Field>
                              <div className="flex justify-end gap-1.5">
                                <Button
                                  type="button"
                                  variant="quiet"
                                  onClick={() => setEditingId("")}
                                >
                                  Done
                                </Button>
                                <Button
                                  type="button"
                                  variant="primary"
                                  disabled={!editText.trim() || !editSendAt || savingEdit}
                                  onClick={() => void saveEditScheduled(item)}
                                >
                                  Update schedule
                                </Button>
                              </div>
                            </div>
                          ) : (
                            <Text size="meta" tone="default" wrap className="whitespace-pre-wrap">
                              {spansToText(item.content)}
                            </Text>
                          )}
                        </Surface>
                      );
                    })
                  : null}

                {showReminders
                  ? reminders.map((item) => (
                      <Surface
                        key={item.id}
                        tone="card"
                        radius="md"
                        className="flex flex-col gap-2 p-3"
                      >
                        <div className="flex items-center justify-between gap-2">
                          <div className="flex items-center gap-2">
                            <AlarmClock aria-hidden="true" />
                            <Text size="control" weight="semibold" tone="bright">
                              {item.sender_name || "Reminder"}
                            </Text>
                            <Badge>{dateTimeFmt.format(new Date(item.remind_at))}</Badge>
                          </div>
                          <div className="flex items-center gap-1">
                            <Button
                              type="button"
                              variant="secondary"
                              onClick={() => {
                                onOpenChange(false);
                                const base = item.conversation_id
                                  ? conversationPath(spaceId, { id: item.conversation_id })
                                  : spaceChatPath(spaceId);
                                onNavigate(
                                  `${base}${base.includes("?") ? "&" : "?"}message=${encodeURIComponent(item.message_id)}`,
                                );
                              }}
                            >
                              Jump
                            </Button>
                            <Button
                              type="button"
                              variant="quiet"
                              icon={Trash2}
                              onClick={() => void deleteReminder(item)}
                            >
                              Remove
                            </Button>
                          </div>
                        </div>
                        {item.note ? (
                          <Text size="meta" tone="bright">
                            {item.note}
                          </Text>
                        ) : null}
                        {item.preview ? (
                          <Text size="meta" tone="muted" wrap>
                            {item.preview}
                          </Text>
                        ) : null}
                      </Surface>
                    ))
                  : null}
              </>
            )}
          </div>
        </DialogBody>
      </DialogContent>
    </Dialog>
  );
}
