import { useMemo } from "react";
import { isPrivateAudience } from "@/features/spaces/api/channel_audience";
import type { SpaceConversation } from "@/features/spaces/api/dto/entities";

const newestFirst = (a: SpaceConversation, b: SpaceConversation) =>
  b.updated_at.localeCompare(a.updated_at);

/** The direct messages and groups inside one Space. */
export const directConversations = (conversations: readonly SpaceConversation[]) =>
  conversations.filter(isPrivateAudience).sort(newestFirst);

export const useDirectConversations = (conversations: readonly SpaceConversation[] | undefined) =>
  useMemo(() => (conversations ? directConversations(conversations) : undefined), [conversations]);
