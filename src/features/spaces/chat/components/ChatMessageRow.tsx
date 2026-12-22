import { memo, useState } from "react";
import { Copy, MessagesSquare, Pencil, RefreshCw, Reply, SmilePlus, Trash2 } from "lucide-react";
import {
  AddReactionButton,
  Badge,
  ChannelMessage,
  ChannelMessageText,
  ChannelReactions,
  commitScrollPosition,
  ContextMenu,
  ContextMenuContent,
  ContextMenuTrigger,
  IconButton,
  isOutgoingConversationMessage,
  MessageToolRows,
  MessageTools,
  ReactionChip,
  ThreadRepliesButton,
  useNotice,
  type MessageTool,
} from "@misty/ui";
import { LinkPreviews } from "@/features/files";
import type { SpaceMessage } from "@/features/spaces/api/dto/entities";
import type { SpaceChatMessagesProps } from "./ChatMessages";
import { MessageAttachments } from "./MessageAttachments";
import { ChatAgentAvatar, ChatAvatar } from "./ChatAvatar";
import { AgentReplySteps } from "./AgentReplySteps";
import { usePersonalAgentsStore } from "@/features/agents";
import { usePinTool } from "./pin_tool";
import { isAgentAuthoredMessage, spansToText } from "./message_text";
import { useScopedChatPanel } from "@/features/spaces/chat/chat_side_panel_store";
import { SpacePostCard } from "@/features/spaces/handoffs/SpacePostCard";
import { readSpacePost } from "@/features/spaces/handoffs/space_posts";
import { ChatEmojiPicker, isJumbo } from "@/features/spaces/chat/emoji/ChatEmojiPicker";
import { messageTextForLinks, Span, ReplyLine, EditBox } from "./ChatMessageParts";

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

export function agentOwnerBadgeText(message: SpaceMessage): string {
  const owner = message.sender?.run_by_name?.trim();
  return owner ? `@${owner}'s agent` : "Agent";
}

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
  "nodes",
  "spaceId",
  "onRetry",
  "hasOlderMessages",
  "memberColors",
  "canManageMessages",
  "myRoleIds",
] as const satisfies readonly (keyof SpaceChatMessagesProps)[];

function useAgentGone(message: SpaceMessage): boolean {
  const agentId = message.agent?.agent_id ?? "";
  const known = usePersonalAgentsStore((state) =>
    state.agents.length ? state.agents.some((item) => item.id === agentId) : true,
  );
  return Boolean(agentId) && !message.conversation_id && !known;
}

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
  const [menuOpen, setMenuOpen] = useState(false);
  const [contextOpen, setContextOpen] = useState(false);
  const [pickerOpen, setPickerOpen] = useState(false);
  const agent = isAgentAuthoredMessage(message);
  const agentGone = useAgentGone(message);
  const color = agent ? undefined : props.memberColors?.get(message.sender_user_id);
  const mentionsMe =
    message.sender_user_id !== props.currentUserId &&
    message.content.some(
      (span) =>
        span.type === "mention" &&
        (("user_id" in span && span.user_id === props.currentUserId) ||
          ("role_id" in span && Boolean(props.myRoleIds?.includes(span.role_id)))),
    );
  const editingThis = props.editingMessageId === message.id;
  const pin = usePinTool(props.spaceId, message, props.isOwner || Boolean(props.canManageMessages));
  const post = readSpacePost(message);
  const { onRetry } = props;
  const failed = message.local_delivery_state === "failed";
  const sent = !message.local_delivery_state;
  useNotice(failed, {
    message: "Message couldn’t be sent.",
    tone: "error",
    action: onRetry ? { label: "Retry", onSelect: () => onRetry(message) } : undefined,
  });
  const text = spansToText(message.content);
  const jumbo = !agent && message.content.every((span) => span.type === "text") && isJumbo(text);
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
  const copy = () =>
    void navigator.clipboard
      .writeText(
        message.content.map((span) => (span.type === "text" ? span.text : span.label)).join(""),
      )
      .catch(() => props.onError("Could not copy this message. Try selecting its text."));
  const open = useScopedChatPanel((panel) => panel.openThread);
  const openThread = () => open(message.id);
  const edit = () => requestAnimationFrame(() => props.onBeginEditing(message));
  const tools: MessageTool[] = [];
  if (canReact)
    tools.push({
      id: "react",
      icon: SmilePlus,
      label: "Add reaction",
      onSelect: () => setPickerOpen(true),
    });
  if (props.canWrite)
    tools.push({
      id: "reply",
      icon: Reply,
      label: "Reply",
      quick: !canEdit,
      onSelect: () => props.onReply(message.id),
    });
  if (canEdit)
    tools.push({ id: "edit", icon: Pencil, label: "Edit message", quick: true, onSelect: edit });
  if (sent && canThread)
    tools.push({
      id: "thread",
      icon: MessagesSquare,
      label: message.reply_count ? "Open thread" : "Create thread",
      quick: true,
      onSelect: openThread,
    });
  if (pin) tools.push(pin);
  tools.push({ id: "copy", icon: Copy, label: "Copy text", onSelect: copy });
  if (canDelete)
    tools.push({
      id: "delete",
      icon: Trash2,
      label: "Delete message",
      danger: true,
      onSelect: () => props.onDelete(message),
    });
  const picker = canReact ? (
    <ChatEmojiPicker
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
    <MessageTools tools={tools} lead={picker} open={menuOpen} onOpenChange={setMenuOpen} />
  ) : undefined;
  const shownReactions = (message.reactions ?? []).filter((reaction) => reaction.count > 0);
  const outgoing = isOutgoingConversationMessage(
    {
      role:
        agent || message.sender_kind === "agent" || Boolean(message.sender_agent_id)
          ? "agent"
          : "human",
      userId: message.sender_user_id,
    },
    props.currentUserId,
  );
  const row = (
    <ChannelMessage
      id={`message-${message.id}`}
      data-message-id={message.id}
      outgoing={outgoing}
      name={agentGone ? `${message.sender_name} (no longer here)` : message.sender_name}
      badge={
        message.sender_kind === "agent" ? <Badge>{agentOwnerBadgeText(message)}</Badge> : undefined
      }
      color={color}
      grouped={grouped}
      avatar={
        agent ? (
          <ChatAgentAvatar
            agentId={message.agent?.agent_id ?? message.sender_agent_id}
            name={message.agent?.name ?? message.sender_name}
            avatar={message.agent?.avatar}
            size="lg"
          />
        ) : (
          <ChatAvatar
            id={message.sender_user_id || message.sender_name}
            name={message.sender_name}
            src={avatarUrl || undefined}
            size="lg"
            outline={avatarOutline}
          />
        )
      }
      time={time.format(new Date(message.created_at))}
      timeFull={fullDateTime.format(new Date(message.created_at))}
      dateTime={message.created_at}
      mentioned={mentionsMe}
      editing={editingThis}
      pending={message.local_delivery_state === "sending"}
      active={menuOpen || contextOpen || pickerOpen}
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
            <LinkPreviews text={messageTextForLinks(message.content)} />
            <MessageAttachments message={message} spaceId={props.spaceId} />
            {shownReactions.length ? (
              <ChannelReactions
                add={
                  canReact ? (
                    <ChatEmojiPicker side="right" align="start" onSelect={react}>
                      <AddReactionButton />
                    </ChatEmojiPicker>
                  ) : undefined
                }
              >
                {shownReactions.map((reaction) => (
                  <ReactionChip
                    key={reaction.emoji}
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
      ) : post ? (
        <SpacePostCard
          message={message}
          post={post}
          spaceId={props.spaceId}
          onError={props.onError}
        />
      ) : (
        <>
          {message.agent ? (
            <AgentReplySteps steps={message.agent.steps} model={message.agent.model} />
          ) : null}
          <ChannelMessageText
            jumbo={jumbo}
            failed={failed}
            edited={
              message.edited_at
                ? `Edited ${fullDateTime.format(new Date(message.edited_at))}`
                : undefined
            }
          >
            {message.content.map((span, index) => (
              <Span key={index} span={span} plainMentions={agent && !message.agent} />
            ))}
          </ChannelMessageText>
        </>
      )}
    </ChannelMessage>
  );
  if (editingThis) return row;
  return (
    <ContextMenu onOpenChange={setContextOpen}>
      <ContextMenuTrigger asChild>{row}</ContextMenuTrigger>
      <ContextMenuContent aria-label="Message actions">
        <MessageToolRows tools={tools} />
      </ContextMenuContent>
    </ContextMenu>
  );
}
