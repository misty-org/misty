import type { SpaceConversation } from "@/features/spaces/api/dto/entities";
import { channelAudience } from "@/features/spaces/api/channel_audience";

export function directPeer(conversation: SpaceConversation, currentUserId?: string) {
  return conversation.participants.find(
    (person) => person.kind === "person" && person.user_id && person.user_id !== currentUserId,
  );
}

export function conversationName(conversation: SpaceConversation, currentUserId?: string) {
  if (channelAudience(conversation) === "direct") {
    const peer = directPeer(conversation, currentUserId);
    return (
      peer?.name || peer?.email || conversation.left_name || conversation.title || "Direct chat"
    );
  }
  return conversation.title || "Conversation";
}

export function isPrivateChannel(conversation: SpaceConversation, defaultRoleId?: string): boolean {
  if (!defaultRoleId) return false;
  return (conversation.overwrites ?? []).some(
    (overwrite) => overwrite.role_id === defaultRoleId && overwrite.deny.includes("messages.read"),
  );
}
