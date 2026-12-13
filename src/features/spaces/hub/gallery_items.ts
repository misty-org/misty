import type { SpaceConversation } from "@/features/spaces/api/dto/conversation_types";
import type { ItemVisibility, VisibilityItemKind } from "@/features/spaces/api/visibility";
import { conversationPath } from "@/features/spaces/chat/chat_route";

export type GalleryKind = "chat";

export interface GalleryItem {
  key: string;
  kind: GalleryKind;
  title: string;
  updatedAt: string;
  creatorId: string;
  href: string;
  excerpt?: string;
  people?: string[];
  visibility?: ItemVisibility;
  toggle?: { kind: VisibilityItemKind; id: string };
  private?: boolean;
  remove?: () => Promise<unknown>;
  removeLabel?: string;
}

export function chatItem(
  spaceId: string,
  conversation: SpaceConversation,
  me: string,
): GalleryItem {
  const people = conversation.participants
    .filter((person) => person.agent_id || person.user_id !== me)
    .map((person) => person.name)
    .filter(Boolean);
  return {
    key: `chat:${conversation.id}`,
    kind: "chat",
    title: conversation.title.trim() || people.join(", ") || "Untitled chat",
    updatedAt: conversation.updated_at || conversation.created_at,
    creatorId: conversation.created_by_user_id,
    href: conversationPath(spaceId, conversation),
    people,
  };
}
