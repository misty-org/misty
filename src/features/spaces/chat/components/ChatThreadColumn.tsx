import {
  TeamRequestActions,
  type TeamComposerContext,
} from "@/features/spaces/chat/composer/TeamRequestActions";
import { Fragment, useMemo, useRef, useState, type FormEvent, type ReactNode } from "react";
import { RefreshCw, Smile, X } from "lucide-react";
import type { SpaceMessage } from "@/features/spaces/api/dto/entities";
import {
  Button,
  PaneLoading,
  ChannelDivider,
  ChannelMessage,
  ChannelMessageText,
  ComposerDock,
  composerScrollClass,
  FramedBar,
  IconButton,
  isOutgoingConversationMessage,
  TypingLine,
  MessageComposer,
  MessageComposerSend,
  Text,
} from "@misty/ui";
import {
  buildChatDisplayRows,
  memberOutlineFor,
  useMemberAvatarUrls,
  useMemberOutlines,
} from "./ChatDisplay";
import { ChatAgentAvatar, ChatAvatar } from "./ChatAvatar";
import { Span } from "./ChatMessageParts";
import { isAgentAuthoredMessage } from "./message_text";
import { useScopedChatPanel } from "@/features/spaces/chat/chat_side_panel_store";
import { ChatEmojiPicker } from "@/features/spaces/chat/emoji/ChatEmojiPicker";
import { useChatScroll } from "@/shared/hooks/use_chat_scroll";
import { useSpaceChatDraft } from "@/features/spaces/chat/composer/use_space_chat_draft";
import { useUserStore } from "@/features/account/core";

const MAX_REPLY_LENGTH = 3000;

const time = new Intl.DateTimeFormat(undefined, { hour: "numeric", minute: "2-digit" });
const fullDateTime = new Intl.DateTimeFormat(undefined, {
  weekday: "long",
  month: "long",
  day: "numeric",
  year: "numeric",
  hour: "numeric",
  minute: "2-digit",
});
const longDate = new Intl.DateTimeFormat(undefined, {
  weekday: "long",
  month: "long",
  day: "numeric",
  year: "numeric",
});

export function ChatThreadHeader({
  channelName,
  onClose,
}: {
  channelName: string;
  onClose?: () => void;
}) {
  const storeClose = useScopedChatPanel((panel) => panel.closeThread);
  return (
    <FramedBar
      start={
        <>
          <Text as="h2" size="control" weight="semibold" tone="bright" className="min-w-0 shrink">
            Thread
          </Text>
          <Text size="control" tone="muted" className="min-w-0 flex-1">
            {channelName}
          </Text>
        </>
      }
    >
      <IconButton label="Close thread" onClick={onClose ?? storeClose}>
        <X />
      </IconButton>
    </FramedBar>
  );
}

export function ChatThreadColumn({
  team,
  spaceId,
  threadId,
  root,
  replies,
  loading,
  loadingOlder,
  hasOlder,
  error,
  canWrite,
  typingLabel,
  channelName,
  currentUserId,
  memberColors,
  onTypingInput,
  onStopTyping,
  onLoadOlder,
  onSend,
  onRetry,
}: {
  spaceId: string;
  team?: TeamComposerContext;
  threadId: string;
  root: SpaceMessage | undefined;
  replies: SpaceMessage[];
  loading: boolean;
  loadingOlder: boolean;
  hasOlder: boolean;
  error: string;
  canWrite: boolean;
  typingLabel: string;
  channelName: string;
  currentUserId?: string;
  memberColors?: Map<string, string>;
  onTypingInput: (text: string) => void;
  onStopTyping: () => void;
  onLoadOlder: () => Promise<boolean>;
  onSend(text: string): Promise<void>;
  onRetry?: (message: SpaceMessage) => void;
}) {
  const accountUserId = useUserStore((state) => state.me?.id || state.accountId);
  const viewerUserId = currentUserId ?? accountUserId;
  const { text, setText } = useSpaceChatDraft(spaceId, `thread:${threadId}`);
  const [emojiOpen, setEmojiOpen] = useState(false);
  const textarea = useRef<HTMLTextAreaElement>(null);
  const form = useRef<HTMLFormElement>(null);
  const everyone = useMemo(() => (root ? [root, ...replies] : replies), [root, replies]);
  const avatars = useMemberAvatarUrls(spaceId, everyone);
  const outlines = useMemberOutlines(spaceId, everyone);
  const rows = useMemo(() => buildChatDisplayRows(everyone), [everyone]);
  const replyRows = root ? rows.slice(1) : rows;
  const scroll = useChatScroll({
    memoryKey: `thread:${spaceId}:${threadId}`,
    ready: !loading,
    size: everyone.length,
    loadOlder: hasOlder ? onLoadOlder : undefined,
  });
  const submit = (event: FormEvent) => {
    event.preventDefault();
    const value = text;
    if (!value.trim()) return;
    setText("");
    onStopTyping();
    void onSend(value);
  };
  const focusEnd = () =>
    requestAnimationFrame(() => {
      const area = textarea.current;
      if (!area) return;
      area.focus();
      area.setSelectionRange(area.value.length, area.value.length);
    });
  const entry = (message: SpaceMessage, grouped: boolean): ReactNode => {
    const agent = isAgentAuthoredMessage(message);
    const outgoing = isOutgoingConversationMessage(
      {
        role:
          agent || message.sender_kind === "agent" || Boolean(message.sender_agent_id)
            ? "agent"
            : "human",
        userId: message.sender_user_id,
      },
      viewerUserId,
    );
    const failed = message.local_delivery_state === "failed";
    const avatarUrl = message.origin?.author_avatar_url || avatars.get(message.sender_user_id);
    return (
      <ChannelMessage
        key={message.id}
        outgoing={outgoing}
        data-message-id={message.id}
        data-delivery={message.local_delivery_state}
        name={message.sender_name}
        color={agent ? undefined : memberColors?.get(message.sender_user_id)}
        grouped={grouped}
        avatar={
          agent ? (
            <ChatAgentAvatar
              agentId={message.sender_agent_id}
              name={message.sender_name}
              size="lg"
            />
          ) : (
            <ChatAvatar
              id={message.sender_user_id || message.sender_name}
              name={message.sender_name}
              src={avatarUrl || undefined}
              size="lg"
              outline={memberOutlineFor(outlines, message)}
            />
          )
        }
        time={time.format(new Date(message.created_at))}
        timeFull={fullDateTime.format(new Date(message.created_at))}
        dateTime={message.created_at}
        pending={message.local_delivery_state === "sending"}
        after={
          failed ? (
            <div role="status" className="flex min-w-0 max-w-full items-center gap-1">
              <Text size="caption" tone="failed">
                Not sent
              </Text>
              {onRetry && (
                <Button variant="quiet" icon={RefreshCw} onClick={() => onRetry(message)}>
                  Retry
                </Button>
              )}
            </div>
          ) : undefined
        }
      >
        <ChannelMessageText failed={failed}>
          {message.content.map((span, index) => (
            <Span key={index} span={span} plainMentions={agent} />
          ))}
        </ChannelMessageText>
      </ChannelMessage>
    );
  };
  const replyCount = root ? (root.reply_count ?? replies.length) : 0;
  return (
    <section aria-label="Thread" className="flex min-h-0 flex-1 flex-col">
      <div
        ref={scroll.scrollRef}
        onScroll={scroll.onScroll}
        className={`misty-scrollbar-flush misty-scrollbar-stable min-h-0 flex-1 overflow-y-auto pt-4 [overflow-anchor:none] ${composerScrollClass}`}
      >
        {root ? (
          <>
            <div className="px-4">
              <ChannelDivider label={longDate.format(new Date(root.created_at))} kind="date" />
            </div>
            {entry(root, false)}
            <div className="px-4">
              <ChannelDivider label={replyCount === 1 ? "1 reply" : `${replyCount} replies`} />
            </div>
          </>
        ) : (
          <Text as="p" size="control" tone="muted" wrap className="m-0 px-4">
            This message is no longer here.
          </Text>
        )}
        {loadingOlder ? <PaneLoading label="Loading older replies" inline /> : null}
        {loading && replies.length === 0 ? <PaneLoading label="Loading replies" inline /> : null}
        {replyRows.map(({ message, compact, dateLabel }, index) => (
          <Fragment key={message.id}>
            {dateLabel && (root || index > 0) ? (
              <div className="px-4">
                <ChannelDivider label={longDate.format(new Date(message.created_at))} kind="date" />
              </div>
            ) : null}
            {entry(message, compact && index > 0)}
          </Fragment>
        ))}
        {error && !loading ? (
          <Text as="p" size="control" tone="failed" wrap className="m-0 px-4 pt-2">
            {error}
          </Text>
        ) : null}
      </div>
      {canWrite && root ? (
        <ComposerDock aria-label="Reply composer">
          <TypingLine label={typingLabel || undefined} />
          <TeamRequestActions context={team} text={text} threadId={threadId} />
          <form ref={form} onSubmit={submit}>
            <MessageComposer
              variant="dock"
              inputRef={textarea}
              inputProps={{
                "aria-label": "Reply",
                maxLength: MAX_REPLY_LENGTH,
                value: text,
                placeholder: `Reply in ${channelName}`,
                onChange: (event) => {
                  setText(event.target.value);
                  onTypingInput(event.target.value);
                },
                onKeyDown: (event) => {
                  if (event.nativeEvent.isComposing || event.keyCode === 229) return;
                  if (event.key === "Enter" && !event.shiftKey) {
                    event.preventDefault();
                    if (!event.repeat) form.current?.requestSubmit();
                  }
                },
              }}
              end={
                <>
                  <ChatEmojiPicker
                    side="top"
                    align="end"
                    open={emojiOpen}
                    onOpenChange={setEmojiOpen}
                    onSelect={(emoji) => {
                      setText((current) => current + emoji);
                      focusEnd();
                    }}
                  >
                    <IconButton label="Emoji" aria-pressed={emojiOpen}>
                      <Smile />
                    </IconButton>
                  </ChatEmojiPicker>
                  <MessageComposerSend type="submit" label="Send reply" disabled={!text.trim()} />
                </>
              }
            />
          </form>
        </ComposerDock>
      ) : null}
    </section>
  );
}
