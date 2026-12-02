import { spacesSnapshot } from "@/features/app-windows";
import { homeSpaceOf } from "@/features/agents/personal/agent_home_space";
import { usePersonalAgentsStore } from "@/features/agents/personal/personal_agents_store";
import { spacesGateway } from "@/features/agents/spaces-gateway/spaces_gateway";

interface AgentArtifactInput {
  agentId: string;
  path: string;
}

function agentHome(agentId: string): { id: string; name: string } {
  const { accountId, agents } = usePersonalAgentsStore.getState();
  const agent = agents.find((candidate) => candidate.id === agentId) ?? null;
  const id = homeSpaceOf(accountId, agent);
  if (!id) throw new Error("Sign in to save this to a Space.");
  const space = spacesSnapshot().spaces.find((candidate) => candidate.id === id);
  return { id, name: space?.name ?? "the Space" };
}

export async function saveAgentArtifact(input: AgentArtifactInput) {
  const home = agentHome(input.agentId);
  const file = await spacesGateway
    .get()
    .saveFileAsArtifact(home.id, input.path, undefined, { agent_id: input.agentId });
  return { space: { id: home.id, name: home.name }, file };
}
