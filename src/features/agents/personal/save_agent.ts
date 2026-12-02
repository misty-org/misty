import type { AgentProfile, AgentProfileInput } from "@/shared/schemas";
import { personalAgentsAPI } from "./personal_agents_api";
import { usePersonalAgentsStore } from "./personal_agents_store";
import { copyAgentToSpace } from "./space_agent_sync";

function remember(saved: AgentProfile) {
  usePersonalAgentsStore.setState((state) => ({
    agents: state.agents.some((agent) => agent.id === saved.id)
      ? state.agents.map((agent) => (agent.id === saved.id ? saved : agent))
      : [...state.agents, saved],
  }));
  return saved;
}

export async function saveAgent(
  input: AgentProfileInput & { version?: number },
  id?: string,
  options?: { spaceId?: string },
): Promise<AgentProfile> {
  return remember(await personalAgentsAPI.save(input, id, options));
}

export async function copyAgent(agent: AgentProfile, spaceId: string): Promise<AgentProfile> {
  return remember(await copyAgentToSpace(agent, spaceId));
}

export async function removeAgent(id: string): Promise<void> {
  await personalAgentsAPI.remove(id);
  usePersonalAgentsStore.setState((state) => ({
    agents: state.agents.filter((agent) => agent.id !== id),
  }));
}

export function updateAgent(
  agent: AgentProfile,
  change: { name?: string; role?: string; voice?: string },
): Promise<AgentProfile> {
  const {
    name,
    role,
    description,
    instructions,
    icon,
    avatar,
    voice,
    reasoning_effort,
    enabled,
    engine,
    engine_model,
    version,
  } = agent;
  return saveAgent(
    {
      name: (change.name ?? name).trim(),
      role: (change.role ?? role).trim(),
      description,
      instructions,
      icon,
      avatar,
      voice: change.voice ?? voice,
      reasoning_effort,
      enabled,
      engine,
      engine_model,
      version,
    },
    agent.id,
  );
}
