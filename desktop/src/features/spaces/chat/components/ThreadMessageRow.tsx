import { useState } from "react";
import { Bot, Copy, ListTodo, Pencil, RefreshCw, SmilePlus, Trash2 } from "lucide-react";
import type { SpaceMessage } from "@/features/spaces/api/dto/entities";
import { LinkPreviews } from "@/features/file-access";
import {
  AddReactionButton,
  Button,
  ChannelMessage,
  ChannelMessageText,
  ChannelReactions,
  ContextMenu,
  ContextMenuContent,
  ContextMenuTrigger,
  IconButton,
  isOutgoingConversationMessage,
  MessageToolRows,
  MessageTools,
  notify,
  Text,
  type MessageTool,
} from "@misty-ui/desktop";
import { ChatAvatar } from "./ChatAvatar";
import { EditBox, FormattedMessageContent, messageTextForLinks } from "./ChatMessageParts";
import { ReactionChipWithWho } from "./ChatMessageExtras";
import { PollCard } from "./PollCard";
import { EventCard } from "./EventCard";
import { HandToBotDialog, MakeTaskFromMessageDialog } from "./MessageAppDialogs";
import { useMentionableAgents } from "@/features/spaces/chat/ownAgents";
import { MessageAttachments } from "./MessageAttachments";
import { usePinTool } from "./pinTool";
import { spansToText } from "./messageText";
import { usePersonOpener } from "@/features/spaces/members/personOpener";
import { ChatEmojiPicker } from "@/features/spaces/chat/emoji/ChatEmojiPicker";

const time = new Intl.DateTimeFormat(undefined, { hour: "numeric", minute: "2-digit" });
const fullDateTime = new Intl.DateTimeFormat(undefined, {
  weekday: "long",
  month: "long",
  day: "numeric",
  year: "numeric",
  hour: "numeric",
  minute: "2-digit",
});

export function ThreadMessageRow({
  spaceId,
  message,
  grouped,
  viewerUserId,
  avatarUrl,
  avatarOutline,
  color,
  myRoleIds,
  canWrite,
  canReact,
  canManageMessages,
  isOwner,
  editing,
  editingText,
  editSaving,
  onBeginEdit,
  onEditTextChange,
  onSaveEdit,
  onCancelEdit,
  onToggleReaction,
  onDelete,
  onRetry,
}: {
  spaceId: string;
  message: SpaceMessage;
  grouped: boolean;
  viewerUserId?: string;
  avatarUrl?: string;
  avatarOutline?: string;
  color?: string;
  myRoleIds?: string[];
  canWrite: boolean;
  canReact: boolean;
  canManageMessages: boolean;
  isOwner: boolean;
  editing: boolean;
  editingText: string;
  editSaving: boolean;
  onBeginEdit: (message: SpaceMessage) => void;
  onEditTextChange: (value: string) => void;
  onSaveEdit: (message: SpaceMessage) => void;
  onCancelEdit: () => void;
  onToggleReaction?: (message: SpaceMessage, emoji: string, reacted: boolean) => void;
  onDelete?: (message: SpaceMessage) => void;
  onRetry?: (message: SpaceMessage) => void;
}) {
  const [contextOpen, setContextOpen] = useState(false);
  const [pickerOpen, setPickerOpen] = useState(false);
  const [makeTaskOpen, setMakeTaskOpen] = useState(false);
  const [botDialogOpen, setBotDialogOpen] = useState(false);
  const ownBots = useMentionableAgents(viewerUserId, spaceId);
  const openPerson = usePersonOpener();
  const pin = usePinTool(spaceId, message, isOwner || canManageMessages);
  const failed = message.local_delivery_state === "failed";
  const sent = !message.local_delivery_state;
  const canEdit =
    sent && canWrite && message.sender_kind === "person" && message.sender_user_id === viewerUserId;
  const canDelete =
    sent && canWrite && (message.sender_user_id === viewerUserId || isOwner || canManageMessages);
  const reactedWith = (emoji: string) =>
    message.reactions?.some((reaction) => reaction.emoji === emoji && reaction.reacted_by_me) ??
    false;
  const react = (emoji: string) => onToggleReaction?.(message, emoji, reactedWith(emoji));
  const copy = () =>
    void navigator.clipboard
      .writeText(spansToText(message.content))
      .catch(() => notify({ message: "Could not copy this message.", tone: "error" }));
  const tools: MessageTool[] = [];
  if (canReact && onToggleReaction) {
    tools.push({
      id: "react",
      icon: SmilePlus,
      label: "Add reaction",
      onSelect: () => setPickerOpen(true),
    });
  }
  if (canEdit) {
    tools.push({
      id: "edit",
      icon: Pencil,
      label: "Edit message",
      quick: true,
      onSelect: () => onBeginEdit(message),
    });
  }
  if (pin) tools.push(pin);
  if (sent) {
    tools.push({
      id: "make-task",
      icon: ListTodo,
      label: "Make a task",
      onSelect: () => setMakeTaskOpen(true),
    });
    if (ownBots.length > 0) {
      tools.push({
        id: "send-to-bot",
        icon: Bot,
        label: "Send to Bot",
        onSelect: () => setBotDialogOpen(true),
      });
    }
  }
  tools.push({ id: "copy", icon: Copy, label: "Copy text", onSelect: copy });
  if (canDelete && onDelete) {
    tools.push({
      id: "delete",
      icon: Trash2,
      label: "Delete message",
      danger: true,
      onSelect: () => onDelete(message),
    });
  }
  const picker =
    canReact && onToggleReaction ? (
      <ChatEmojiPicker
        spaceId={spaceId}
        side="left"
        align="start"
        open={pickerOpen}
        onOpenChange={setPickerOpen}
        onSelect={react}
      >
        <IconButton label="Add reaction" aria-pressed={pickerOpen}>
          <SmilePlus />
        </IconButton>
      </ChatEmojiPicker>
    ) : null;
  const outgoing = isOutgoingConversationMessage(
    { role: "human", userId: message.sender_user_id },
    viewerUserId,
  );
  const mentionsMe =
    message.sender_user_id !== viewerUserId &&
    message.content.some(
      (span) =>
        span.type === "mention" &&
        (("user_id" in span && span.user_id === viewerUserId) ||
          ("role_id" in span && Boolean(myRoleIds?.includes(span.role_id)))),
    );
  const shownReactions = (message.reactions ?? []).filter((reaction) => reaction.count > 0);
  const bar = editing ? undefined : sent ? <MessageTools tools={tools} lead={picker} /> : undefined;

  const row = (
    <ChannelMessage
      outgoing={outgoing}
      data-message-id={message.id}
      data-delivery={message.local_delivery_state}
      name={message.sender_name}
      color={color}
      onOpenSender={
        openPerson && message.sender_kind === "person" && message.sender_user_id
          ? () => openPerson({ user_id: message.sender_user_id, name: message.sender_name })
          : undefined
      }
      grouped={grouped}
      avatar={
        <ChatAvatar
          id={message.sender_user_id || message.sender_name}
          name={message.sender_name}
          src={avatarUrl || undefined}
          size="lg"
          outline={avatarOutline}
        />
      }
      time={time.format(new Date(message.created_at))}
      timeFull={fullDateTime.format(new Date(message.created_at))}
      dateTime={message.created_at}
      mentioned={mentionsMe}
      editing={editing}
      pending={message.local_delivery_state === "sending"}
      active={contextOpen || pickerOpen}
      tools={bar}
      after={
        editing ? undefined : (
          <>
            <LinkPreviews text={messageTextForLinks(message.content)} />
            <MessageAttachments
              message={message}
              spaceId={spaceId}
              canEditAttachments={sent && (canEdit || canDelete)}
            />
            {shownReactions.length > 0 ? (
              <ChannelReactions
                add={
                  canReact && onToggleReaction ? (
                    <ChatEmojiPicker spaceId={spaceId} side="right" align="start" onSelect={react}>
                      <AddReactionButton />
                    </ChatEmojiPicker>
                  ) : undefined
                }
              >
                {shownReactions.map((reaction) => (
                  <ReactionChipWithWho
                    key={reaction.emoji}
                    spaceId={spaceId}
                    messageId={message.id}
                    emoji={reaction.emoji}
                    count={reaction.count}
                    mine={reaction.reacted_by_me === true}
                    disabled={!canReact || !onToggleReaction}
                    onToggle={() => react(reaction.emoji)}
                  />
                ))}
              </ChannelReactions>
            ) : null}
            {failed ? (
              <div role="status" className="flex min-w-0 max-w-full items-center gap-1">
                <Text size="caption" tone="failed">
                  Not sent
                </Text>
                {onRetry ? (
                  <Button variant="quiet" icon={RefreshCw} onClick={() => onRetry(message)}>
                    Retry
                  </Button>
                ) : null}
              </div>
            ) : null}
          </>
        )
      }
    >
      {editing ? (
        <EditBox
          message={message}
          text={editingText}
          saving={editSaving}
          onText={onEditTextChange}
          onCancel={onCancelEdit}
          onSubmit={(event) => {
            event.preventDefault();
            onSaveEdit(message);
          }}
        />
      ) : message.poll ? (
        <PollCard
          spaceId={spaceId}
          poll={message.poll}
          canVote={canReact}
          canManage={
            sent &&
            (Boolean(viewerUserId && message.poll.created_by_user_id === viewerUserId) ||
              isOwner ||
              canManageMessages)
          }
        />
      ) : message.event ? (
        <EventCard
          spaceId={spaceId}
          event={message.event}
          canManage={
            sent &&
            (Boolean(viewerUserId && message.event.created_by_user_id === viewerUserId) ||
              isOwner ||
              canManageMessages)
          }
        />
      ) : (
        <ChannelMessageText failed={failed}>
          <FormattedMessageContent spans={message.content} spaceId={spaceId} />
          {message.edited_at ? (
            <Text size="caption" tone="muted" className="ml-1">
              (edited)
            </Text>
          ) : null}
        </ChannelMessageText>
      )}
    </ChannelMessage>
  );

  if (!sent || editing) return row;
  return (
    <>
      <ContextMenu onOpenChange={setContextOpen}>
        <ContextMenuTrigger asChild>
          <div>{row}</div>
        </ContextMenuTrigger>
        <ContextMenuContent>
          <MessageToolRows tools={tools} />
        </ContextMenuContent>
      </ContextMenu>
      {makeTaskOpen ? (
        <MakeTaskFromMessageDialog
          spaceId={spaceId}
          message={message}
          open={makeTaskOpen}
          onOpenChange={setMakeTaskOpen}
        />
      ) : null}
      {botDialogOpen ? (
        <HandToBotDialog
          spaceId={spaceId}
          message={message}
          currentUserId={viewerUserId}
          open={botDialogOpen}
          onOpenChange={setBotDialogOpen}
        />
      ) : null}
    </>
  );
}
