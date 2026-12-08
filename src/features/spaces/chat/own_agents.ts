import { useEffect, useMemo } from "react";
import { useAgentAccountId, usePersonalAgentsStore } from "@/features/agents";
import type { MentionableAgent } from "./use_space_message_spans_store";

function useLoadedAgents() {
  const accountId = useAgentAccountId();
  const agents = usePersonalAgentsStore((state) => state.agents);
  useEffect(() => {
    if (accountId && !usePersonalAgentsStore.getState().agents.length)
      void usePersonalAgentsStore.getState().load(accountId);
  }, [accountId]);
  return agents;
}

export function useMentionableAgents(
  userId: string | undefined,
  spaceId: string,
): MentionableAgent[] {
  const agents = useLoadedAgents();
  return useMemo(() => {
    if (!userId) return [];
    return agents
      .filter((agent) => agent.enabled && !agent.system_managed && agent.space_id === spaceId)
      .map((agent) => ({
        agent_id: agent.id,
        agent_name: agent.name,
        owner_user_id: agent.owner_user_id,
      }));
  }, [agents, userId, spaceId]);
}
