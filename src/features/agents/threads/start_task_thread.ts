import { usePersonalAgentsStore } from "@/features/agents/personal/personal_agents_store";
import { startAgentThread } from "./agent_channel";

export async function startTaskThread(input: {
  agentId: string;
  title: string;
  instruction: string;
}): Promise<string> {
  const agent = usePersonalAgentsStore.getState().agents.find((item) => item.id === input.agentId);
  if (!agent) throw new Error("That agent isn't set up on this computer.");
  const place = await startAgentThread({
    agentId: agent.id,
    title: input.title,
    prompt: input.instruction,
    open: true,
  });
  return place.threadId;
}
