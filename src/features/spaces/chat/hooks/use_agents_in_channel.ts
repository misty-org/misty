import { useMemo } from "react";
import { useNow } from "@misty/ui";
import type { SpaceMessage } from "@/features/spaces/api/dto/entities";
import {
  memberAgentsIn,
  useMemberAgents,
  type MemberAgentStatus,
} from "@/features/spaces/list/member_agents";

export interface AgentInChannel {
  userId: string;
  agentId: string;
  name: string;
  status: MemberAgentStatus;
}

function agentsAskedHere(messages: SpaceMessage[]) {
  const asked = new Map<string, string>();
  for (const message of messages) {
    if (!message.sender_user_id) continue;
    if (message.sender_kind === "agent" && message.sender_agent_id)
      asked.set(`${message.sender_user_id}:${message.sender_agent_id}`, message.sender_name);
    for (const span of message.content)
      if (span.type === "mention" && "agent_id" in span)
        asked.set(`${message.sender_user_id}:${span.agent_id}`, span.label.replace(/^@/, ""));
  }
  return asked;
}

function talking(status: MemberAgentStatus) {
  return (
    status.state === "working" &&
    (!status.doing || status.doing === "thinking") &&
    !status.files?.length
  );
}

export function useAgentsInChannel(spaceId: string, messages: SpaceMessage[]) {
  const bySpace = useMemberAgents((state) => state.bySpace);
  const now = useNow();
  const asked = useMemo(() => agentsAskedHere(messages), [messages]);
  return useMemo(() => {
    const typing: AgentInChannel[] = [];
    const working: AgentInChannel[] = [];
    for (const { userId, agent } of memberAgentsIn({ bySpace }, spaceId, now)) {
      if (agent.state === "resting") continue;
      const named = asked.get(`${userId}:${agent.id}`);
      if (named === undefined) continue;
      const entry = { userId, agentId: agent.id, name: agent.name || named, status: agent };
      (talking(agent) ? typing : working).push(entry);
    }
    return { typing, working };
  }, [asked, bySpace, now, spaceId]);
}
