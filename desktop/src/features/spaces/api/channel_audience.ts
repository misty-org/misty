import type { ChannelAudience, SpaceConversation } from "./dto/conversation_types";

export function channelAudience(
  conversation: Pick<SpaceConversation, "audience">,
): ChannelAudience {
  return conversation.audience ?? "space";
}

export const isPrivateAudience = (conversation: Pick<SpaceConversation, "audience">) =>
  channelAudience(conversation) !== "space";
