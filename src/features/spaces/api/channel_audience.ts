import type { ChannelAudience, ChannelMode, SpaceConversation } from "./dto/conversation_types";

export function channelAudience(
  conversation: Pick<SpaceConversation, "audience">,
): ChannelAudience {
  return conversation.audience ?? "space";
}

export function channelMode(
  conversation: Pick<SpaceConversation, "kind" | "audience">,
): ChannelMode {
  const audience = channelAudience(conversation);
  if (conversation.kind === "voice") return "voice";
  if (conversation.kind === "agent") return audience === "single" ? "single" : "multi";
  return audience === "direct" ? "direct" : "group";
}

export const isPrivateAudience = (conversation: Pick<SpaceConversation, "audience">) =>
  channelAudience(conversation) !== "space";
