import { useEffect, useMemo } from "react";
import { useAgentAccountId, usePersonalAgentsStore } from "@/features/agents";
import type { MentionableAgent } from "./use_space_message_spans_store";

function useLoadedAgents() {
  const accountId = useAgentAccountId();
  const agents = usePersonalAgentsStore((state) =>
    state.accountId === accountId ? state.agents : undefined,
  );
  const needsAgents = !agents?.length;
  useEffect(() => {
    if (accountId && needsAgents) void usePersonalAgentsStore.getState().load(accountId);
  }, [accountId, needsAgents]);
  return agents;
}

export function useMentionableAgents(
  userId: string | undefined,
  spaceId: string,
): MentionableAgent[] {
  const agents = useLoadedAgents();
  return useMemo(() => {
    if (!userId || !agents) return [];
    return agents
      .filter(
        (agent) =>
          agent.enabled &&
          !agent.system_managed &&
          agent.space_id === spaceId &&
          agent.owner_user_id === userId,
      )
      .map((agent) => ({
        agent_id: agent.id,
        agent_name: agent.name,
        owner_user_id: agent.owner_user_id,
      }));
  }, [agents, userId, spaceId]);
}
