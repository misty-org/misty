import { spaceWindow, type SpaceWindowIdentity } from "@/features/app-windows";
import type { GlobalAiConversation } from "./conversation_types";

export function conversationInSpace(
  conversation: Pick<GlobalAiConversation, "spaceId">,
  space: SpaceWindowIdentity = spaceWindow(),
): boolean {
  return Boolean(conversation.spaceId) && conversation.spaceId === space.spaceId;
}

export function placeUnplacedChats<T extends Pick<GlobalAiConversation, "spaceId" | "agentId">>(
  conversations: T[],
  agents: { id: string; space_id?: string }[],
): T[] {
  if (conversations.every((chat) => chat.spaceId || !chat.agentId)) return conversations;
  return conversations.flatMap((chat) => {
    if (chat.spaceId || !chat.agentId) return [chat];
    const home = agents.find((agent) => agent.id === chat.agentId)?.space_id;
    return home ? [{ ...chat, spaceId: home }] : [];
  });
}
