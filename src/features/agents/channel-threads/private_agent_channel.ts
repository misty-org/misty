import type { SpaceChannelInfo } from "@/features/agents/spaces-gateway/spaces_gateway";

// The service deliberately returns open=true for all agent threads. Privacy
// comes from the channel audience, never a thread flag or an empty member list.
export function privateAgentChannel(channel: SpaceChannelInfo, spaceId: string, account: string) {
  return Boolean(
    account &&
    spaceId &&
    channel.space_id === spaceId &&
    channel.agent_id &&
    channel.kind === "agent" &&
    channel.audience === "single" &&
    channel.created_by_user_id === account &&
    !channel.archived_at &&
    !channel.agent_unavailable &&
    channel.project_member !== false &&
    channel.readable === true &&
    channel.permissions?.includes("messages.write") &&
    Array.isArray(channel.participants) &&
    channel.participants.every((person) => !person.user_id || person.user_id === account),
  );
}
