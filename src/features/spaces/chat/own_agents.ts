import { useEffect, useMemo, useRef } from "react";
import { useAgentAccountId, usePersonalAgentsStore } from "@/features/agents";
import { useSpaceWindowStore } from "@/features/app-windows";
import { spacesAPI } from "@/features/spaces/api/api";
import type { SpaceConversation, SpaceMessage } from "@/features/spaces/api/dto/entities";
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

export function useOwnMentionableAgents(userId: string | undefined): MentionableAgent[] {
  const agents = useLoadedAgents();
  const personal = useSpaceWindowStore((state) => state.personalSpaceId);
  return useMemo(
    () =>
      userId
        ? agents
            .filter(
              (agent) =>
                agent.enabled &&
                !agent.system_managed &&
                (!personal || agent.space_id === personal) &&
                (!agent.owner_user_id || agent.owner_user_id === userId),
            )
            .map((agent) => ({
              agent_id: agent.id,
              agent_name: agent.name,
              owner_user_id: userId,
            }))
        : [],
    [agents, userId, personal],
  );
}

export function useMentionableAgents(
  userId: string | undefined,
  spaceId: string,
  groupConversation?: SpaceConversation,
): MentionableAgent[] {
  const agents = useLoadedAgents();
  const own = useOwnMentionableAgents(userId);
  return useMemo(() => {
    if (!userId) return [];
    if (groupConversation) {
      const here = groupConversation.participants.flatMap((person) =>
        person.kind === "agent" && person.agent_id
          ? [
              {
                agent_id: person.agent_id,
                agent_name: person.name,
                owner_user_id: person.owner_user_id,
              },
            ]
          : [],
      );
      const known = new Set(here.map((agent) => agent.agent_id));
      return [...here, ...own.filter((agent) => !known.has(agent.agent_id))];
    }
    return agents
      .filter((agent) => agent.enabled && !agent.system_managed && agent.space_id === spaceId)
      .map((agent) => ({
        agent_id: agent.id,
        agent_name: agent.name,
        owner_user_id: agent.owner_user_id,
      }));
  }, [agents, own, userId, spaceId, groupConversation]);
}

export function useBringMentionedAgents(
  spaceId: string,
  agents: readonly MentionableAgent[],
  groupConversationId = "",
  userId = "",
) {
  const brought = useRef(new Set<string>());
  return async (content: SpaceMessage["content"]) => {
    const mentioned = new Set(
      content.flatMap((span) =>
        span.type === "mention" && "agent_id" in span && span.agent_id ? [span.agent_id] : [],
      ),
    );
    if (!groupConversationId) return;
    for (const agent of agents) {
      if (userId && agent.owner_user_id !== userId) continue;
      const key = `${spaceId}:${groupConversationId}:${agent.agent_id}`;
      if (!mentioned.has(agent.agent_id) || brought.current.has(key)) continue;
      await spacesAPI.addConversationAgent(
        spaceId,
        groupConversationId,
        agent.agent_id,
        agent.agent_name,
      );
      brought.current.add(key);
    }
  };
}
