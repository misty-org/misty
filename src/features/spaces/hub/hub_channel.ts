import { CORE_SYSTEM_INSTRUCTIONS } from "@misty/sdk";
import {
  spaceAgentsAPI,
  type SpaceAgent,
  type SpaceAgentDefinition,
} from "@/features/agents/api/space_agents";
import { hubAPI, type SpaceHub, type SpaceHubMemory } from "./hub_api";
import { spacesAPI } from "@/features/spaces/api/api";

async function createHubAgentChannel(
  spaceId: string,
  { name, purpose, engine }: { name: string; purpose: string; engine: string },
) {
  const slug =
    name
      .toLowerCase()
      .replace(/[^a-z0-9]+/g, "-")
      .replace(/^-+|-+$/g, "")
      .slice(0, 48) || "agent";
  const agentId = `${slug}-${Math.random().toString(36).slice(2, 8)}`;
  await spaceAgentsAPI.put(spaceId, agentId, {
    name,
    role: purpose.slice(0, 140),
    description: purpose.slice(0, 500),
    instructions: purpose,
    icon: "",
    avatar: {},
    engine_id: engine,
    engine_model: "",
    reasoning_effort: "",
    origin: "orchestrator",
    revision: 0,
    skills: [],
    plugins: [],
    mcp_servers: [],
    connectors: [],
  });
  const created = await spacesAPI.createConversation(spaceId, name, {
    kind: "agent",
    agentId,
    audience: "space",
  });
  return { channelId: created.id, name: created.title, agentId };
}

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

export async function setUpHub(
  spaceId: string,
  hub: SpaceHub,
  engine: string,
): Promise<SpaceHub> {
  const made = await createHubAgentChannel(spaceId, {
    name: hub.name,
    purpose: hubInstructions(hub),
    engine,
  });
  return hubAPI.update(spaceId, {
    enabled: true,
    conversation_id: made.channelId,
    agent_id: made.agentId,
  });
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

export async function setHubEngine(spaceId: string, hub: SpaceHub, engine: string): Promise<void> {
  const agent = await hubAgent(spaceId, hub);
  if (!agent) throw new Error("Hub's agent isn't available.");
  await putHubAgent(spaceId, agent, {
    engine_id: engine,
    engine_model: "",
    reasoning_effort: "",
  });
}

export async function setHubServers(
  spaceId: string,
  hub: SpaceHub,
  servers: string[],
): Promise<SpaceAgent> {
  const agent = await hubAgent(spaceId, hub);
  if (!agent) throw new Error("Hub's agent isn't available.");
  await putHubAgent(spaceId, agent, { mcp_servers: [...new Set(servers)] });
  const saved = await hubAgent(spaceId, hub);
  if (!saved) throw new Error("Hub's agent isn't available.");
  return saved;
}
