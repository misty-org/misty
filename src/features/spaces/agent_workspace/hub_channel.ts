import { CORE_SYSTEM_INSTRUCTIONS } from "@misty/sdk";
import { spaceAgentsAPI, type SpaceAgent, type SpaceAgentDefinition } from "@/features/agents";
import { hubAPI, type SpaceHub, type SpaceHubMemory } from "./hub_api";

export function hubInstructions(hub: SpaceHub, memories: SpaceHubMemory[] = []): string {
  const remembered = memories
    .slice(0, 40)
    .map((memory) => `- ${memory.title}: ${memory.content}`)
    .join("\n");
  return [
    CORE_SYSTEM_INSTRUCTIONS,
    hub.instructions?.trim(),
    hub.context_text?.trim(),
    remembered && `What this Space asked you to remember:\n${remembered}`,
  ]
    .filter(Boolean)
    .join("\n");
}

async function hubAgent(spaceId: string, hub: SpaceHub): Promise<SpaceAgent | undefined> {
  const { agents } = await spaceAgentsAPI.list(spaceId);
  return agents.find((item) => item.agent_id === hub.agent_id);
}

function putHubAgent(spaceId: string, agent: SpaceAgent, patch: Partial<SpaceAgentDefinition>) {
  return spaceAgentsAPI.put(spaceId, agent.agent_id, {
    name: agent.agent_name,
    role: agent.role,
    description: agent.description,
    instructions: agent.instructions,
    icon: agent.icon,
    avatar: agent.avatar,
    engine_id: agent.engine_id,
    engine_model: agent.engine_model,
    reasoning_effort: agent.reasoning_effort,
    origin: agent.origin,
    revision: agent.revision,
    skills: agent.skills,
    plugins: agent.plugins,
    mcp_servers: agent.mcp_servers,
    connectors: agent.connectors,
    ...patch,
  });
}

export async function syncHubAgent(spaceId: string, hub: SpaceHub): Promise<void> {
  if (!hub.agent_id) return;
  const agent = await hubAgent(spaceId, hub);
  const { memories } = await hubAPI.listMemories(spaceId);
  const instructions = hubInstructions(hub, memories ?? []);
  if (!agent?.can_edit || (agent.instructions === instructions && agent.agent_name === hub.name)) {
    return;
  }
  await putHubAgent(spaceId, agent, { name: hub.name, instructions });
}
