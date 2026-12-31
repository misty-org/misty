import { memo, useState } from "react";
import {
  MessagesSquare,
  Pencil,
  Phone,
  Pin,
  RefreshCw,
  SmilePlus,
  Trash2,
  UserPlus,
} from "lucide-react";
import {
  AddReactionButton,
  ChannelMessage,
  ChannelMessageText,
  ChannelReactions,
  ChannelSystemMessage,
  Checkbox,
  commitScrollPosition,
  ContextMenu,
  ContextMenuContent,
  ContextMenuTrigger,
  IconButton,
  isOutgoingConversationMessage,
  MessageToolRows,
  MessageTools,
  ThreadRepliesButton,
  useNotice,
} from "@misty-ui/desktop";
import { LinkPreviews } from "@/features/file-access";
import type { SpaceMessage } from "@/features/spaces/api/dto/entities";
import type { SpaceChatMessagesProps } from "./ChatMessages";
import { MessageAttachments } from "./MessageAttachments";
import { ChatAvatar } from "./ChatAvatar";
import { usePinTool } from "./pinTool";
import { spansToText } from "./messageText";
import { useScopedChatPanel } from "@/features/spaces/chat/chatSidePanelStore";
import { usePersonOpener } from "@/features/spaces/members/personOpener";
import { claimedWork } from "@misty/work/spaces/claimedWork";
import { isBroadcastMentionSpan } from "@misty/work/spaces/messageList";
import { ClaimCard } from "./ClaimCard";
import { PollCard } from "./PollCard";
import { EventCard } from "./EventCard";
import { ChatEmojiPicker, isJumbo } from "@/features/spaces/chat/emoji/ChatEmojiPicker";
import {
  messageTextForLinks,
  FormattedMessageContent,
  ReplyLine,
  EditBox,
} from "./ChatMessageParts";
import {
  ForwardedMessageCard,
  MessageReferenceCards,
  ReactionChipWithWho,
} from "./ChatMessageExtras";
import { useMentionableAgents } from "@/features/spaces/chat/ownAgents";
import { ChatMessageRowDialogs } from "./ChatMessageRowDialogs";
import { buildMessageRowTools } from "./messageRowTools";

const time = new Intl.DateTimeFormat(undefined, { hour: "numeric", minute: "2-digit" });
const fullDateTime = new Intl.DateTimeFormat(undefined, {
  weekday: "long",
  month: "long",
  day: "numeric",
  year: "numeric",
  hour: "numeric",
  minute: "2-digit",
  second: "2-digit",
});

export interface RowProps {
  message: SpaceMessage;
  grouped: boolean;
  avatarUrl: string;
  avatarOutline?: string;
  replied: SpaceMessage | undefined;
  repliedAvatarUrl: string;
  repliedAvatarOutline?: string;
  replyCount: number;
  props: SpaceChatMessagesProps;
}

const rowFields = [
  "canWrite",
  "canReact",
  "canCreateThreads",
  "currentUserId",
  "isOwner",
  "spaceId",
  "onRetry",
  "hasOlderMessages",
  "memberColors",
  "canManageMessages",
  "myRoleIds",
  "selectingMessages",
  "selectedMessageIds",
] as const satisfies readonly (keyof SpaceChatMessagesProps)[];

export const MessageRow = memo(MessageRowView, (previous, next) => {
  if (
    previous.message !== next.message ||
    previous.grouped !== next.grouped ||
    previous.avatarUrl !== next.avatarUrl ||
    previous.avatarOutline !== next.avatarOutline ||
    previous.replied !== next.replied ||
    previous.repliedAvatarUrl !== next.repliedAvatarUrl ||
    previous.repliedAvatarOutline !== next.repliedAvatarOutline ||
    previous.replyCount !== next.replyCount ||
    rowFields.some((field) => previous.props[field] !== next.props[field])
  )
    return false;
  const id = next.message.id;
  const was = previous.props.editingMessageId === id;
  const is = next.props.editingMessageId === id;
  return (
    was === is &&
    (!is ||
      (previous.props.editingText === next.props.editingText &&
        previous.props.editSaving === next.props.editSaving))
  );
});

function MessageRowView({
  message,
  grouped,
  avatarUrl,
  avatarOutline,
  replied,
  repliedAvatarUrl,
  repliedAvatarOutline,
  replyCount,
  props,
}: RowProps) {
  const [contextOpen, setContextOpen] = useState(false);
  const [pickerOpen, setPickerOpen] = useState(false);
  const [remindOpen, setRemindOpen] = useState(false);
  const [forwardOpen, setForwardOpen] = useState(false);
  const [reportOpen, setReportOpen] = useState(false);
  const [makeTaskOpen, setMakeTaskOpen] = useState(false);
  const [botDialogOpen, setBotDialogOpen] = useState(false);
  const ownBots = useMentionableAgents(props.currentUserId, props.spaceId);
  const pin = usePinTool(props.spaceId, message, props.isOwner || Boolean(props.canManageMessages));
  const { onRetry } = props;
  const failed = message.local_delivery_state === "failed";
  useNotice(failed && message.sender_kind !== "system", {
    message: "Message couldn’t be sent.",
    tone: "error",
    action: onRetry ? { label: "Retry", onSelect: () => onRetry(message) } : undefined,
  });
  const open = useScopedChatPanel((panel) => panel.openThread);
  const openPerson = usePersonOpener();
  if (message.sender_kind === "system" && message.system_kind) {
    const icon =
      message.system_kind === "pinned" ? (
        <Pin aria-hidden="true" />
      ) : message.system_kind === "renamed" ? (
        <Pencil aria-hidden="true" />
      ) : message.system_kind === "thread_started" ? (
        <MessagesSquare aria-hidden="true" />
      ) : message.system_kind === "call_started" ? (
        <Phone aria-hidden="true" />
      ) : (
        <UserPlus aria-hidden="true" />
      );
    return (
      <ChannelSystemMessage
        id={`message-${message.id}`}
        icon={icon}
        text={spansToText(message.content)}
        time={time.format(new Date(message.created_at))}
        timeFull={fullDateTime.format(new Date(message.created_at))}
        dateTime={message.created_at}
      />
    );
  }
  const color = props.memberColors?.get(message.sender_user_id);
  const mentionsMe =
    !message.silent &&
    message.sender_user_id !== props.currentUserId &&
    (message.content.some(
      (span) =>
        isBroadcastMentionSpan(span) ||
        (span.type === "mention" &&
          (("user_id" in span && span.user_id === props.currentUserId) ||
            ("role_id" in span && Boolean(props.myRoleIds?.includes(span.role_id))))),
    ) ||
      Boolean(
        message.reply_notify !== false &&
        props.currentUserId &&
        (message.reply_to_sender_user_id === props.currentUserId ||
          replied?.sender_user_id === props.currentUserId),
      ));
  const editingThis = props.editingMessageId === message.id;
  const claimed = claimedWork(message);
  const sent = !message.local_delivery_state;
  const text = spansToText(message.content);
  const jumbo = message.content.every((span) => span.type === "text") && isJumbo(text);
  const canEdit =
    props.canWrite &&
    message.sender_kind === "person" &&
    message.sender_user_id === props.currentUserId;
  const canDelete =
    props.canWrite &&
    (message.sender_user_id === props.currentUserId ||
      props.isOwner ||
      Boolean(props.canManageMessages));
  const canReact = props.canReact ?? props.canWrite;
  const canThread = Boolean(message.reply_count) || (props.canCreateThreads ?? props.canWrite);
  const reactedWith = (emoji: string) =>
    message.reactions?.some((reaction) => reaction.emoji === emoji && reaction.reacted_by_me) ??
    false;
  const react = (emoji: string) => props.onToggleReaction(message, emoji, reactedWith(emoji));
  const openThread = () => open(message.id);
  const edit = () => requestAnimationFrame(() => props.onBeginEditing(message));
  const tools = buildMessageRowTools({
    spaceId: props.spaceId,
    message,
    currentUserId: props.currentUserId,
    canWrite: props.canWrite,
    canReact,
    canEdit,
    canDelete,
    canThread,
    sent,
    hasOwnBots: ownBots.length > 0,
    selectingMessages: props.selectingMessages,
    pin,
    onReply: props.onReply,
    onEdit: edit,
    onOpenThread: openThread,
    onOpenPicker: () => setPickerOpen(true),
    onOpenForward: () => setForwardOpen(true),
    onOpenRemind: () => setRemindOpen(true),
    onOpenMakeTask: () => setMakeTaskOpen(true),
    onOpenBotDialog: () => setBotDialogOpen(true),
    onOpenReport: () => setReportOpen(true),
    onBeginSelect: props.onBeginSelectMessages,
    onDelete: props.onDelete,
    onError: props.onError,
  });
  const picker = canReact ? (
    <ChatEmojiPicker
      spaceId={props.spaceId}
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
  const bar = editingThis ? undefined : failed ? (
    <>
      {onRetry ? (
        <IconButton label="Retry" onClick={() => onRetry(message)}>
          <RefreshCw />
        </IconButton>
      ) : null}
      {canDelete ? (
        <IconButton label="Delete" onClick={() => props.onDelete(message)}>
          <Trash2 />
        </IconButton>
      ) : null}
    </>
  ) : sent ? (
    <MessageTools tools={tools} lead={picker} />
  ) : undefined;
  const shownReactions = (message.reactions ?? []).filter((reaction) => reaction.count > 0);
  const outgoing = isOutgoingConversationMessage(
    {
      role: "human",
      userId: message.sender_user_id,
    },
    props.currentUserId,
  );
  const row = (
    <ChannelMessage
      id={`message-${message.id}`}
      data-message-id={message.id}
      outgoing={outgoing}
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
      editing={editingThis}
      pending={message.local_delivery_state === "sending"}
      active={contextOpen || pickerOpen}
      tools={bar}
      reply={
        message.reply_to_message_id ? (
          <ReplyLine
            replied={replied}
            avatarUrl={repliedAvatarUrl}
            avatarOutline={repliedAvatarOutline}
            color={replied ? props.memberColors?.get(replied.sender_user_id) : undefined}
            earlier={!replied && Boolean(props.hasOlderMessages)}
            onOpen={() => {
              const id = message.reply_to_message_id ?? "";
              const target = document.getElementById(`message-${id}`);
              if (target) {
                target.scrollIntoView({ block: "center" });
                commitScrollPosition(target);
              } else if (id && props.hasOlderMessages) props.onJumpToMessage?.(id);
            }}
          />
        ) : undefined
      }
      after={
        editingThis ? undefined : (
          <>
            {message.forwarded ? (
              <ForwardedMessageCard spaceId={props.spaceId} forwarded={message.forwarded} />
            ) : null}
            <MessageReferenceCards message={message} />
            <LinkPreviews text={messageTextForLinks(message.content)} />
            <MessageAttachments
              message={message}
              spaceId={props.spaceId}
              canEditAttachments={sent && (canEdit || canDelete)}
            />
            {shownReactions.length ? (
              <ChannelReactions
                add={
                  canReact ? (
                    <ChatEmojiPicker
                      spaceId={props.spaceId}
                      side="right"
                      align="start"
                      onSelect={react}
                    >
                      <AddReactionButton />
                    </ChatEmojiPicker>
                  ) : undefined
                }
              >
                {shownReactions.map((reaction) => (
                  <ReactionChipWithWho
                    key={reaction.emoji}
                    spaceId={props.spaceId}
                    messageId={message.id}
                    emoji={reaction.emoji}
                    count={reaction.count}
                    mine={reaction.reacted_by_me === true}
                    disabled={!canReact}
                    onToggle={() => react(reaction.emoji)}
                  />
                ))}
              </ChannelReactions>
            ) : null}
            {replyCount > 0 ? <ThreadRepliesButton count={replyCount} onOpen={openThread} /> : null}
          </>
        )
      }
    >
      {editingThis ? (
        <EditBox
          message={message}
          text={props.editingText}
          saving={props.editSaving}
          onText={props.onEditingText}
          onCancel={props.onCancelEditing}
          onSubmit={props.onSaveEdited}
        />
      ) : claimed ? (
        <ClaimCard work={claimed} />
      ) : message.poll ? (
        <PollCard
          spaceId={props.spaceId}
          poll={message.poll}
          canVote={canReact}
          canManage={
            sent &&
            (Boolean(
              props.currentUserId && message.poll.created_by_user_id === props.currentUserId,
            ) ||
              props.isOwner ||
              Boolean(props.canManageMessages))
          }
        />
      ) : message.event ? (
        <EventCard
          spaceId={props.spaceId}
          event={message.event}
          canManage={
            sent &&
            (Boolean(
              props.currentUserId && message.event.created_by_user_id === props.currentUserId,
            ) ||
              props.isOwner ||
              Boolean(props.canManageMessages))
          }
        />
      ) : (
        <>
          <ChannelMessageText
            jumbo={jumbo}
            failed={failed}
            edited={
              message.edited_at
                ? `Edited ${fullDateTime.format(new Date(message.edited_at))}`
                : message.silent
                  ? "Sent silently"
                  : undefined
            }
          >
            <FormattedMessageContent
              spans={message.content}
              jumbo={jumbo}
              spaceId={props.spaceId}
            />
          </ChannelMessageText>
        </>
      )}
    </ChannelMessage>
  );
  if (editingThis) return row;
  if (props.selectingMessages) {
    const selected = Boolean(props.selectedMessageIds?.has(message.id));
    return (
      <div className="flex items-start gap-1 pl-3">
        <div className="flex w-6 shrink-0 items-center justify-center pt-2">
          {sent && canDelete ? (
            <Checkbox
              aria-label={`Select message from ${message.sender_name}`}
              checked={selected}
              onCheckedChange={() => props.onToggleSelectMessage?.(message.id)}
            />
          ) : null}
        </div>
        <div className="min-w-0 flex-1">{row}</div>
      </div>
    );
  }
  return (
    <>
      <ContextMenu onOpenChange={setContextOpen}>
        <ContextMenuTrigger asChild>{row}</ContextMenuTrigger>
        <ContextMenuContent aria-label="Message actions">
          <MessageToolRows tools={tools} />
        </ContextMenuContent>
      </ContextMenu>
      <ChatMessageRowDialogs
        spaceId={props.spaceId}
        message={message}
        currentUserId={props.currentUserId}
        remindOpen={remindOpen}
        setRemindOpen={setRemindOpen}
        forwardOpen={forwardOpen}
        setForwardOpen={setForwardOpen}
        reportOpen={reportOpen}
        setReportOpen={setReportOpen}
        makeTaskOpen={makeTaskOpen}
        setMakeTaskOpen={setMakeTaskOpen}
        botDialogOpen={botDialogOpen}
        setBotDialogOpen={setBotDialogOpen}
      />
    </>
  );
}
