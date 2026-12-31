import { useRef } from "react";
import type { SpaceConversation, SpaceMessage } from "@/features/spaces/api/dto/entities";

export function useFirstUnreadId({
  spaceId,
  conversationId,
  conversation,
  everyoneUnread,
  messages,
  currentUserId,
}: {
  spaceId: string;
  conversationId: string;
  conversation: SpaceConversation | undefined;
  everyoneUnread: number;
  messages: SpaceMessage[];
  currentUserId: string | undefined;
}) {
  const unreadAtOpen = useRef<{ key: string; count: number } | null>(null);
  const openKey = `${spaceId}:${conversationId}`;
  if (unreadAtOpen.current?.key !== openKey && (conversationId ? conversation : true))
    unreadAtOpen.current = {
      key: openKey,
      count: conversationId ? (conversation?.unread_count ?? 0) : everyoneUnread,
    };
  const unreadCount = unreadAtOpen.current?.count ?? 0;
  const fromOthers = unreadCount
    ? messages.filter((message) => message.sender_user_id !== currentUserId)
    : [];
  return unreadCount ? fromOthers[Math.max(0, fromOthers.length - unreadCount)]?.id : undefined;
}
