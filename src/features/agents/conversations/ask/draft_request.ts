import { usePersonalAgentsStore } from "@/features/agents/personal/personal_agents_store";
import { useMistyStore } from "@/features/agents/conversations/state/use_misty_store";
import { requestOpenRoute } from "@/shared/lib/open_route";
import { openAgentThread } from "@/features/agents/threads/open_agent_thread";

export function draftRequestForAgent(agentId: string, text: string): string | undefined {
  const state = useMistyStore.getState();
  if (state.query.trim() && state.query !== text)
    return "Send or clear the message you're writing to your agent first.";
  usePersonalAgentsStore.getState().select("", agentId);
  useMistyStore.setState({ query: text, context: [] });
  openAgentThread(agentId, undefined, (route) => requestOpenRoute(route));
  return undefined;
}
