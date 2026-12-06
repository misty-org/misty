import {
  agentDefinitionKeys,
  type AgentDefinition,
  type AgentProfile,
  type AgentProfileInput,
} from "@/shared/schemas";
import type { SpaceAgent, SpaceAgentDefinition } from "@/features/agents/api/space_agents";

export function definitionOf(agent: AgentProfileInput): Omit<SpaceAgentDefinition, "revision"> {
  return {
    project_id: agent.project_id ?? "",
    name: agent.name.trim(),
    role: agent.role ?? "",
    description: agent.description ?? "",
    instructions: agent.instructions ?? "",
    icon: agent.icon ?? "",
    avatar: agent.avatar ?? {},
    engine_id: agent.engine ?? "",
    engine_model: "",
    reasoning_effort: "",
    origin: agent.origin ?? "",
    skills: agent.skills ?? [],
    plugins: agent.plugins ?? [],
    mcp_servers: agent.mcp_servers ?? [],
    connectors: agent.connectors ?? [],
  };
}

export function definitionFields(agent: AgentProfileInput): AgentDefinition {
  return Object.fromEntries(agentDefinitionKeys.map((key) => [key, agent[key]])) as AgentDefinition;
}

export function sameDefinition(a: AgentProfileInput, b: AgentProfileInput) {
  return JSON.stringify(definitionOf(a)) === JSON.stringify(definitionOf(b));
}

const optional = (value: string) => value || undefined;

function definitionFromSpace(server: SpaceAgent): AgentDefinition {
  return {
    name: server.agent_name,
    role: server.role,
    description: server.description,
    instructions: server.instructions,
    icon: server.icon,
    avatar: server.avatar as AgentProfile["avatar"],
    engine: optional(server.engine_id),
    engine_model: undefined,
    reasoning_effort: "",
    origin: optional(server.origin),
    skills: server.skills,
    plugins: server.plugins,
    mcp_servers: server.mcp_servers,
    connectors: server.connectors,
    project_id: optional(server.project_id),
  };
}

export function withSpace(local: AgentProfile, server: SpaceAgent): AgentProfile {
  return {
    ...local,
    ...definitionFromSpace(server),
    id: server.agent_id,
    owner_user_id: server.owner_user_id,
    space_id: server.space_id,
    revision: server.revision,
    can_edit: server.can_edit,
    system_managed: false,
    created_at: server.added_at || local.created_at,
    updated_at: server.updated_at || local.updated_at,
  };
}

export function fromSpace(server: SpaceAgent): AgentProfile {
  return withSpace(
    {
      id: server.agent_id,
      owner_user_id: server.owner_user_id,
      name: server.agent_name,
      role: "",
      description: "",
      instructions: "",
      icon: "",
      avatar: {},
      reasoning_effort: "",
      enabled: true,
      system_managed: false,
      space_id: server.space_id,
      version: 1,
      created_at: server.added_at,
      updated_at: server.updated_at || server.added_at,
    },
    server,
  );
}

export function differsFromSpace(local: AgentProfile, server: SpaceAgent) {
  const next = withSpace(local, server);
  return JSON.stringify({ ...next, version: 0 }) !== JSON.stringify({ ...local, version: 0 });
}
