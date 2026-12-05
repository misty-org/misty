import { activeCallAgents } from "@/features/agents/calls/active_call";
import { runAgentOf } from "@/features/agents/runs/local-run/run_agents";
import { LocalToolRejected, type LocalToolHandler } from "@/features/agents/tools/host";

const join: LocalToolHandler = async (request) => {
  const agent = runAgentOf(request.runId);
  if (!agent) throw new LocalToolRejected("unavailable", "Only an agent can join a call.");
  const call = activeCallAgents();
  if (!call)
    throw new LocalToolRejected(
      "not_in_call",
      "The person who asked isn't in a call on this computer, so there's no call to join.",
    );
  if (call.has(agent.id)) return { joined: true, already: true };
  call.bring(agent);
  return { joined: true };
};

export const callTools: Record<string, LocalToolHandler> = {
  "space.call.join": join,
};
