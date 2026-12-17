import { useEffect } from "react";
import { useLocation, useNavigate } from "react-router-dom";
import { Pin, X } from "lucide-react";
import {
  EmptyState,
  ErrorState,
  FramedBar,
  IconButton,
  PaneLoading,
  PinnedMessageCard,
  PinnedMessageList,
  Text,
} from "@misty/ui";
import type { SpaceMessage } from "@/features/spaces/api/dto/entities";
import { useSpaceCan } from "@/features/spaces/roles/use_space_roles";
import { useScopedChatPanel } from "@/features/spaces/chat/chat_side_panel_store";
import { ChatAgentAvatar, ChatAvatar } from "./ChatAvatar";
import { memberOutlineFor, useMemberAvatarUrls, useMemberOutlines } from "./ChatDisplay";
import { spansToText } from "./message_text";
import { pinnedChatKey, useCanPin, usePinnedStore } from "./pinned_store";

const noMessages: SpaceMessage[] = [];

const timeFormat = new Intl.DateTimeFormat(undefined, { hour: "numeric", minute: "2-digit" });
const dateFormat = new Intl.DateTimeFormat(undefined, { month: "short", day: "numeric" });

function formatPinTime(iso: string): string {
  const date = new Date(iso);
  if (Number.isNaN(date.getTime())) return "";
  const now = new Date();
  const sameDay =
    date.getFullYear() === now.getFullYear() &&
    date.getMonth() === now.getMonth() &&
    date.getDate() === now.getDate();
  if (sameDay) return timeFormat.format(date);
  const yesterday = new Date(now);
  yesterday.setDate(now.getDate() - 1);
  if (
    date.getFullYear() === yesterday.getFullYear() &&
    date.getMonth() === yesterday.getMonth() &&
    date.getDate() === yesterday.getDate()
  )
    return "Yesterday";
  return dateFormat.format(date);
}

export function usePinnedMessagesSync(spaceId: string, conversationId: string) {
  useEffect(() => {
    usePinnedStore.getState().ensure(spaceId, conversationId);
    const onEvent = (event: Event) => {
      const detail = (
        event as CustomEvent<{
          spaceId?: string;
          conversationId?: string;
          event?: { type?: string };
        }>
      ).detail;
      const type = detail?.event?.type;
      if (detail?.spaceId !== spaceId) return;
      if (type !== "message.pinned" && type !== "message.unpinned") return;
      if ((detail.conversationId ?? "") !== conversationId) return;
      void usePinnedStore.getState().load(spaceId, conversationId);
    };
    window.addEventListener("misty:space-message-event", onEvent);
    return () => window.removeEventListener("misty:space-message-event", onEvent);
  }, [spaceId, conversationId]);
}

export function ChatPinnedHeader(props: { spaceId: string; conversationId: string }) {
  const closePinned = useScopedChatPanel((panel) => panel.closePinned);
  const list = usePinnedStore(
    (state) => state.byChat[pinnedChatKey(props.spaceId, props.conversationId)],
  );
  const count = list?.status === "done" ? list.messages.length : 0;
  return <PinnedHeaderBar count={count} onClose={closePinned} />;
}

export function PinnedHeaderBar(props: { count: number; onClose(): void }) {
  const { count } = props;
  return (
    <FramedBar
      start={
        <>
          <Text as="h2" size="control" weight="semibold" tone="bright" className="min-w-0">
            Pinned messages
          </Text>
          {count ? (
            <Text size="meta" tone="muted" className="shrink-0 tabular-nums">
              {count}
            </Text>
          ) : null}
        </>
      }
    >
      <IconButton label="Close pinned messages" onClick={props.onClose}>
        <X />
      </IconButton>
    </FramedBar>
  );
}

export function ChatPinnedList({
  spaceId,
  conversationId,
}: {
  spaceId: string;
  conversationId: string;
}) {
  const list = usePinnedStore((state) => state.byChat[pinnedChatKey(spaceId, conversationId)]);
  const pinned = list?.status === "done" ? list.messages : noMessages;
  const avatars = useMemberAvatarUrls(spaceId, pinned);
  const outlines = useMemberOutlines(spaceId, pinned);
  const canManageMessages = useSpaceCan(spaceId, "messages.manage");
  const canPin = useCanPin(spaceId, canManageMessages);
  const navigate = useNavigate();
  const location = useLocation();

  useEffect(() => {
    void usePinnedStore.getState().load(spaceId, conversationId);
  }, [spaceId, conversationId]);

  const jump = (message: SpaceMessage) => {
    const params = new URLSearchParams(location.search);
    params.set("message", message.id);
    navigate(`${location.pathname}?${params.toString()}`);
  };
  const unpin = (message: SpaceMessage) =>
    void usePinnedStore.getState().setPinned(spaceId, conversationId, message, false);

  if (!list || list.status === "loading") return <PaneLoading label="Pinned messages" />;
  if (list.status === "failed")
    return (
      <ErrorState
        title="Pinned messages couldn’t load"
        action={{
          label: "Try again",
          variant: "secondary",
          onClick: () => void usePinnedStore.getState().load(spaceId, conversationId),
        }}
      />
    );
  if (!list.messages.length)
    return (
      <EmptyState
        icon={Pin}
        title="No pinned messages"
        line="Pin important decisions, links, or checklists from this channel to keep them easy to find."
        explain
      />
    );
  return (
    <PinnedMessageList>
      {list.messages.map((message) => (
        <PinnedMessageCard
          key={message.id}
          name={message.sender_name}
          avatar={
            message.sender_agent_id ? (
              <ChatAgentAvatar
                agentId={message.sender_agent_id}
                name={message.sender_name}
                size="xs"
              />
            ) : (
              <ChatAvatar
                id={message.sender_user_id || message.sender_name}
                name={message.sender_name}
                size="xs"
                src={
                  message.origin?.author_avatar_url ||
                  avatars.get(message.sender_user_id) ||
                  undefined
                }
                outline={memberOutlineFor(outlines, message)}
              />
            )
          }
          time={formatPinTime(message.created_at)}
          dateTime={message.created_at}
          onJump={() => jump(message)}
          onUnpin={canPin ? () => unpin(message) : undefined}
        >
          {spansToText(message.content)}
        </PinnedMessageCard>
      ))}
    </PinnedMessageList>
  );
}
