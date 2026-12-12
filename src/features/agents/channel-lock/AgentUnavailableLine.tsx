import { composerDockClass, Text } from "@misty/ui";
import type { AgentProfile } from "@/shared/schemas/native_agents";
import type { SpaceChannelInfo } from "@/features/agents/spaces-gateway/spaces_gateway";

export type AgentUnavailable = NonNullable<SpaceChannelInfo["agent_unavailable"]>;

export function agentUnavailableLine(reason: AgentUnavailable) {
  if (reason === "private") return "This channel's agent is private now, so it can't run here";
  return "This channel's agent was removed, so it can't run here";
}

export function standInAgent(spaceId: string, channel: SpaceChannelInfo): AgentProfile {
  return {
    id: channel.agent_id ?? "",
    owner_user_id: "",
    name: channel.title,
    role: "",
    description: "",
    instructions: "",
    icon: "",
    avatar: {},
    reasoning_effort: "",
    enabled: false,
    system_managed: false,
    space_id: spaceId,
    version: 1,
    created_at: channel.created_at,
    updated_at: channel.created_at,
  };
}

export function AgentUnavailableLine({ reason }: { reason: AgentUnavailable }) {
  return (
    <div className={composerDockClass}>
      <Text bare size="meta" tone="muted" wrap className="block py-3 text-center">
        {agentUnavailableLine(reason)}
      </Text>
    </div>
  );
}
