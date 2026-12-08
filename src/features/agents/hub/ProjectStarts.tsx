import { useState } from "react";
import { notify } from "@misty/ui";
import { requestOpenRoute } from "@/shared/lib/open_route";
import { draftRequestForAgent } from "@/features/agents/conversations/ask/draft_request";
import { openAgentThread } from "@/features/agents/threads/open_agent_thread";
import { usePersonalAgentsStore } from "@/features/agents/personal/personal_agents_store";
import { NewAgentDialogOpen } from "./AgentPeople";

export function useProjectStarts(spaceId: string, projectId: string) {
  const agents = usePersonalAgentsStore((state) => state.agents);
  const agent = agents.find(
    (item) => item.project_id === projectId && item.enabled && !item.system_managed,
  );
  const [making, setMaking] = useState(false);
  const makeAgent = () => setMaking(true);
  const openChat = () => {
    if (!agent) return makeAgent();
    openAgentThread(agent.id, undefined, (route) => requestOpenRoute(route));
  };
  const ask = (prompt: string) => {
    if (!agent) return makeAgent();
    const problem = draftRequestForAgent(agent.id, prompt);
    if (problem) notify({ message: problem, tone: "error" });
  };
  const dialog = (
    <NewAgentDialogOpen
      open={making}
      onOpenChange={setMaking}
      spaceId={spaceId}
      projectId={projectId || undefined}
    />
  );
  return { makeAgent, openChat, ask, dialog };
}
