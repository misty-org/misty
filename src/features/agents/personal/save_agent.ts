import type { AgentProfile, AgentProfileInput } from "@/shared/schemas";
import { personalAgentsAPI } from "./personal_agents_api";
import { usePersonalAgentsStore } from "./personal_agents_store";
import { startMemory } from "@/features/agents/memory/project_memory_api";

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
  const saved = remember(await personalAgentsAPI.save(input, id, options));
  if (!id && saved.project_id && !saved.system_managed)
    void startMemory({ projectId: saved.project_id, agentId: saved.id });
  return saved;
}

export async function removeAgent(id: string): Promise<void> {
  await personalAgentsAPI.remove(id);
  usePersonalAgentsStore.setState((state) => ({
    agents: state.agents.filter((agent) => agent.id !== id),
  }));
}

export function updateAgent(
  agent: AgentProfile,
  change: { name?: string; role?: string; connectors?: string[] },
): Promise<AgentProfile> {
  const {
    name,
    role,
    description,
    instructions,
    icon,
    avatar,
    reasoning_effort,
    enabled,
    engine,
    version,
    skills,
    plugins,
    mcp_servers,
    connectors,
  } = agent;
  return saveAgent(
    {
      name: (change.name ?? name).trim(),
      role: (change.role ?? role).trim(),
      description,
      instructions,
      icon,
      avatar,
      reasoning_effort,
      enabled,
      engine,
      version,
      skills,
      plugins,
      mcp_servers,
      connectors: change.connectors ?? connectors,
    },
    agent.id,
  );
}
