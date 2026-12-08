import { LocalToolRejected, type LocalToolHandler } from "./host";
import { listSpaces, spaceTargets } from "./space/routing";
import { agentAccountId } from "@/features/agents/personal/agent_account";
import {
  listPersonalAgents,
  personalAgentsAPI,
  spaceForNewAgent,
} from "@/features/agents/personal/personal_agents_api";
import { spaceProjects } from "@/features/agents/spaces-gateway/spaces_gateway";
import type { AgentProfile } from "@/shared/schemas";

const invalid = (message: string) => new LocalToolRejected("invalid_request", message);

interface ConfigureInput {
  operation?: unknown;
  agent_id?: unknown;
  version?: unknown;
  name?: unknown;
  role?: unknown;
  description?: unknown;
  instructions?: unknown;
  avatar_emoji?: unknown;
  enabled?: unknown;
  space?: unknown;
  project?: unknown;
}

const textOf = (value: unknown) => (typeof value === "string" ? value : undefined);

async function projectFor(spaceId: string, wanted: string | undefined): Promise<string> {
  const { projects } = await spaceProjects(spaceId);
  const live = projects.filter((project) => !project.archived_at);
  if (!live.length)
    throw invalid("This Space has no project yet. Ask the person to make one first.");
  if (!wanted) {
    if (live.length === 1) return live[0].id;
    throw invalid(
      `Say which project the agent goes in: ${live.map((project) => project.name).join(", ")}.`,
    );
  }
  const key = wanted.toLowerCase();
  const found = live.find(
    (project) =>
      project.id === wanted ||
      project.key.toLowerCase() === key ||
      project.name.toLowerCase() === key,
  );
  if (!found) throw invalid(`There is no project called ${wanted} in this Space.`);
  return found.id;
}

const list: LocalToolHandler = async () => ({
  agents: await listPersonalAgents(agentAccountId()),
});

const configure: LocalToolHandler = async (request) => {
  const input = request.input as ConfigureInput;
  const operation = input.operation;
  if (operation !== "create" && operation !== "update" && operation !== "delete")
    throw invalid("The tool arguments are invalid.");
  const agents = await listPersonalAgents(agentAccountId());
  const id = textOf(input.agent_id)?.trim() ?? "";
  const current = agents.find((agent) => agent.id === id);
  if (current?.can_edit === false)
    throw invalid("Only this agent's maker, its Space's owner or a moderator can change it.");
  if (operation === "delete") {
    if (!current) throw invalid("That agent doesn't exist.");
    if (current.system_managed) throw invalid("The default Misty agent can't be deleted.");
    await personalAgentsAPI.remove(id);
    return { deleted_agent_id: id };
  }
  if (operation === "update" && !current) throw invalid("That agent doesn't exist.");
  const space = textOf(input.space)?.trim();
  const [target] = space ? spaceTargets(await listSpaces(request), space, "change") : [];
  if (current && target && current.space_id !== target.id)
    throw invalid("An agent stays in the Space it was made in.");
  const base: Partial<AgentProfile> = current ?? {};
  const name = (textOf(input.name) ?? base.name ?? "").trim();
  if (!name) throw invalid("An agent needs a name.");
  const emoji = textOf(input.avatar_emoji);
  const projectId = current
    ? undefined
    : await projectFor(
        target?.id || spaceForNewAgent(),
        textOf(input.project)?.trim() || undefined,
      );
  const saved = await personalAgentsAPI.save(
    {
      name,
      role: textOf(input.role) ?? base.role ?? "",
      description: textOf(input.description) ?? base.description ?? "",
      instructions: textOf(input.instructions) ?? base.instructions ?? "",
      icon: base.icon ?? "",
      avatar: emoji ? { kind: "emoji", emoji } : (base.avatar ?? {}),
      reasoning_effort: base.reasoning_effort ?? "",
      enabled: typeof input.enabled === "boolean" ? input.enabled : (base.enabled ?? true),
      version: typeof input.version === "number" ? input.version : base.version,
      ...(projectId ? { project_id: projectId } : {}),
    },
    current?.id,
    current ? {} : { spaceId: target?.id },
  );
  return { agent: saved };
};

export const agentTools: Record<string, LocalToolHandler> = {
  "agent.list": list,
  "agent.configure": configure,
};
