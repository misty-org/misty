import type { SpaceConversation } from "@/features/spaces/api/dto/entities";

export function conversationName(conversation: SpaceConversation, _currentUserId?: string) {
  return conversation.title || "Conversation";
}

export function isPrivateChannel(conversation: SpaceConversation, defaultRoleId?: string): boolean {
  if (!defaultRoleId) return false;
  return (conversation.overwrites ?? []).some(
    (overwrite) => overwrite.role_id === defaultRoleId && overwrite.deny.includes("messages.read"),
  );
}
