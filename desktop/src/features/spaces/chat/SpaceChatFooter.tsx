import type { FormEvent, MutableRefObject, ReactNode } from "react";
import {
  Button,
  composerDockClass,
  ConfirmDeleteDialog,
  notify,
  Surface,
  Text,
} from "@misty-ui/desktop";
import type { MistyPickerSource } from "@/features/file-access";
import { spacesAPI } from "@/features/spaces/api/api";
import type {
  Space,
  SpaceConversation,
  SpaceMember,
  SpaceMessage,
} from "@/features/spaces/api/dto/entities";
import {
  buildMessageSpans,
  isBroadcastMentionSpan,
  type MentionableAgent,
} from "@misty/work/spaces/messageList";
import { parseSilentMessageText } from "@misty/work/spaces/messageNotices";
import { reloadSpaceConversations, updateSpaceConversations } from "./spaceConversationsResource";
import { SpaceChatComposerHost } from "./composer/SpaceChatComposerHost";
import type { SpaceChatDraft } from "./composer/useSpaceChatDraft";
import { DeleteMessageDialog } from "./components/ChatMessages";
import type { useSpaceChatTyping } from "./hooks/useSpaceChatTyping";

export function SpaceChatFooter(props: {
  spaceId: string;
  conversationId: string;
  currentUserId?: string;
  space?: Space;
  conversation?: SpaceConversation;
  isDirect: boolean;
  dm?: { group: boolean; readOnly: boolean; footer?: ReactNode };
  channelName: string;
  canManageChannel: boolean;
  canWrite: boolean;
  canUpload: boolean;
  canMentionEveryone: boolean;
  members: SpaceMember[];
  agents: MentionableAgent[];
  mentionableRoles: readonly { id: string; name: string; color: string }[];
  messages: SpaceMessage[];
  typing: ReturnType<typeof useSpaceChatTyping>;
  pickerOpen: boolean;
  pickerSource: MistyPickerSource;
  onOpenPicker: (source: MistyPickerSource) => void;
  onClosePicker: () => void;
  onStartCall?: () => void;
  onSubmitDraft: (event: FormEvent, draft: SpaceChatDraft) => Promise<void> | void;
  onBeginEdit: (message: SpaceMessage) => void;
  beginMentionRef: MutableRefObject<(() => void) | null>;
  resetKey: string;
  myTimedOutUntil: string | null;
  unjoinedMentioned: Array<{ id: string; name: string }>;
  onDismissMentioned: () => void;
  onAddMentioned: () => Promise<void>;
  selectingMessages: boolean;
  selectedMessageIds: Set<string>;
  onClearSelection: () => void;
  confirmBulkDelete: boolean;
  setConfirmBulkDelete: (next: boolean) => void;
  bulkDeleting: boolean;
  onRunBulkDelete: () => Promise<void>;
  joiningChannel: boolean;
  onJoinChannel: () => Promise<void>;
  pendingLargeMention: { count: number; draft: SpaceChatDraft } | null;
  setPendingLargeMention: (next: { count: number; draft: SpaceChatDraft } | null) => void;
  messageToDelete: SpaceMessage | null;
  onClearDeleteTarget: () => void;
  onConfirmDeleteMessage: (message: SpaceMessage) => Promise<boolean>;
}) {
  const { spaceId, conversationId, conversation, isDirect, dm, channelName } = props;

  return (
    <>
      {props.unjoinedMentioned.length > 0 && conversation && !isDirect ? (
        <div className="px-4 pb-2">
          <Surface
            tone="card"
            radius="md"
            className="flex items-center justify-between gap-2 px-3 py-2"
          >
            <Text size="meta" tone="default">
              {`${props.unjoinedMentioned.map((item) => `@${item.name}`).join(", ")} ${props.unjoinedMentioned.length === 1 ? "isn't" : "aren't"} in #${channelName} yet.`}
            </Text>
            <div className="flex items-center gap-1.5">
              <Button type="button" variant="quiet" size="sm" onClick={props.onDismissMentioned}>
                Dismiss
              </Button>
              <Button
                type="button"
                variant="primary"
                size="sm"
                onClick={() => void props.onAddMentioned()}
              >
                Add to channel
              </Button>
            </div>
          </Surface>
        </div>
      ) : null}

      {props.selectingMessages ? (
        <div className={composerDockClass}>
          <Surface
            tone="card"
            radius="md"
            className="flex items-center justify-between gap-2 px-3.5 py-2.5"
          >
            <Text size="control" weight="medium" tone="bright">
              {`${props.selectedMessageIds.size} ${props.selectedMessageIds.size === 1 ? "message" : "messages"} selected`}
            </Text>
            <div className="flex items-center gap-1.5">
              <Button type="button" variant="quiet" onClick={props.onClearSelection}>
                Done
              </Button>
              <Button
                type="button"
                variant="danger"
                disabled={props.selectedMessageIds.size === 0 || props.bulkDeleting}
                onClick={() => props.setConfirmBulkDelete(true)}
              >
                Delete selected
              </Button>
            </div>
          </Surface>
        </div>
      ) : props.myTimedOutUntil ? (
        <div className={composerDockClass}>
          <div className="flex items-center justify-center gap-2 py-3">
            <Text size="control" tone="muted">
              {`You are timed out until ${new Intl.DateTimeFormat(undefined, { month: "short", day: "numeric", hour: "numeric", minute: "2-digit" }).format(new Date(props.myTimedOutUntil))}. You can still read messages.`}
            </Text>
          </div>
        </div>
      ) : dm?.readOnly ? (
        (dm.footer ?? null)
      ) : conversation && !isDirect && conversation.archived_at ? (
        <div className={composerDockClass}>
          <div className="flex items-center justify-center gap-3 py-3">
            <Text size="control" tone="muted">
              This channel is archived and read-only.
            </Text>
            {props.canManageChannel ||
            Boolean(props.space?.permissions?.includes("channels.archive")) ? (
              <Button
                type="button"
                variant="secondary"
                onClick={() =>
                  void spacesAPI
                    .archiveConversation(spaceId, conversation.id, false)
                    .then((updated) => {
                      updateSpaceConversations(spaceId, (current) =>
                        current.map((item) => (item.id === updated.id ? updated : item)),
                      );
                      void reloadSpaceConversations(spaceId).catch(() => undefined);
                    })
                    .catch(() =>
                      notify({ message: "Could not unarchive this channel.", tone: "error" }),
                    )
                }
              >
                Unarchive
              </Button>
            ) : null}
          </div>
        </div>
      ) : conversation && !isDirect && conversation.joined === false ? (
        <div className={composerDockClass}>
          <div className="flex items-center justify-center gap-3 py-3">
            <Text size="control" tone="muted">
              {`You are previewing #${channelName}`}
            </Text>
            <Button
              type="button"
              variant="primary"
              disabled={props.joiningChannel}
              onClick={() => void props.onJoinChannel()}
            >
              Join channel
            </Button>
          </div>
        </div>
      ) : (
        <SpaceChatComposerHost
          spaceId={spaceId}
          conversationId={conversationId}
          currentUserId={props.currentUserId}
          members={props.members}
          agents={props.agents}
          roles={props.mentionableRoles}
          canWrite={props.canWrite}
          canUpload={props.canUpload}
          canMentionEveryone={props.canMentionEveryone}
          onStartCall={props.onStartCall}
          typing={props.typing}
          messages={props.messages}
          pickerOpen={props.pickerOpen}
          pickerSource={props.pickerSource}
          onOpenPicker={props.onOpenPicker}
          onClosePicker={props.onClosePicker}
          onSubmit={(event, activeDraft) => {
            if (!isDirect && props.canMentionEveryone) {
              const parsed = parseSilentMessageText(activeDraft.text.trim());
              const spans = buildMessageSpans(
                parsed.text,
                props.members,
                props.agents,
                props.mentionableRoles,
                { allowBroadcastMentions: true },
              );
              const recipientCount = conversation?.participants?.length || props.members.length;
              if (!parsed.silent && recipientCount > 20 && spans.some(isBroadcastMentionSpan)) {
                event.preventDefault();
                props.setPendingLargeMention({ count: recipientCount, draft: activeDraft });
                return;
              }
            }
            void props.onSubmitDraft(event, activeDraft);
          }}
          onSchedule={async (sendAtIso, activeDraft) => {
            const parsedSilent = parseSilentMessageText(activeDraft.text.trim());
            const text = parsedSilent.text.trim();
            const content = text
              ? buildMessageSpans(text, props.members, props.agents, props.mentionableRoles)
              : [];
            try {
              const created = await spacesAPI.scheduleMessage({
                space_id: spaceId,
                conversation_id: conversationId || undefined,
                content,
                artifact_ids: activeDraft.selectedArtifacts.map((item) => item.id),
                attachment_ids: activeDraft.pendingAttachments.map((item) => item.id),
                reply_to_message_id: activeDraft.replyToMessageId || undefined,
                silent: parsedSilent.silent,
                send_at: sendAtIso,
              });
              activeDraft.reset();
              notify({
                message: "Message scheduled.",
                action: {
                  label: "Undo",
                  onSelect: () => {
                    void spacesAPI.deleteScheduledMessage(created.id).catch(() => undefined);
                  },
                },
              });
            } catch (error) {
              notify({
                message:
                  error instanceof Error ? error.message : "Could not schedule this message.",
                tone: "error",
              });
            }
          }}
          onEditLast={() => {
            const mine = [...props.messages]
              .reverse()
              .find(
                (message) =>
                  message.sender_kind === "person" &&
                  message.sender_user_id === props.currentUserId &&
                  !message.local_delivery_state,
              );
            if (mine) props.onBeginEdit(mine);
          }}
          placeholder={
            dm?.group
              ? `Message ${channelName}`
              : isDirect
                ? `Message @${channelName}`
                : `Message #${channelName}`
          }
          beginMentionRef={props.beginMentionRef}
          resetKey={props.resetKey}
        />
      )}

      <DeleteMessageDialog
        open={Boolean(props.messageToDelete)}
        onOpenChange={(open) => {
          if (!open) props.onClearDeleteTarget();
        }}
        onConfirm={() => {
          if (!props.messageToDelete) return;
          void props.onConfirmDeleteMessage(props.messageToDelete).then((removed) => {
            if (removed) props.onClearDeleteTarget();
          });
        }}
      />
      <ConfirmDeleteDialog
        open={props.confirmBulkDelete}
        onOpenChange={(open) => !props.bulkDeleting && props.setConfirmBulkDelete(open)}
        title={`Delete ${props.selectedMessageIds.size} ${props.selectedMessageIds.size === 1 ? "message" : "messages"}?`}
        what="Selected messages will be permanently removed for everyone in this channel."
        confirmLabel="Delete messages"
        onConfirm={props.onRunBulkDelete}
      />
      <ConfirmDeleteDialog
        open={Boolean(props.pendingLargeMention)}
        onOpenChange={(open) => !open && props.setPendingLargeMention(null)}
        title={`Notify ${props.pendingLargeMention?.count ?? 0} people?`}
        what="Your message mentions everyone in this channel and will alert a large group."
        confirmLabel="Send anyway"
        onConfirm={() => {
          if (!props.pendingLargeMention) return;
          const targetDraft = props.pendingLargeMention.draft;
          props.setPendingLargeMention(null);
          void props.onSubmitDraft({ preventDefault() {} } as FormEvent, targetDraft);
        }}
      />
    </>
  );
}
