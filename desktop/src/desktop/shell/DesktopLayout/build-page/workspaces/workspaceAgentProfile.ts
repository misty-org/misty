import type { AgentProfile } from "@/shared/schemas";

export const workspaceChatId = (workspaceId: string) => `workspace:${workspaceId}`;

const agentPrefix = "workspace-agent:";

export const workspaceAgentId = (workspaceId: string) => agentPrefix + workspaceId;

export const workspaceOfAgent = (agentId: string) =>
  agentId.startsWith(agentPrefix) ? agentId.slice(agentPrefix.length) : undefined;

/** Stands in for an agent profile, so a workspace's page can use an agent chat's frame. */
export function workspaceAgentProfile(
  workspaceId: string,
  name: string,
  { account, spaceId, engine }: { account?: string; spaceId?: string; engine?: string } = {},
): AgentProfile {
  return {
    id: workspaceAgentId(workspaceId),
    owner_user_id: account || "local",
    system_managed: false,
    space_id: spaceId ?? "",
    name,
    role: "Workspace coding agent",
    description: "",
    instructions: "",
    icon: "",
    avatar: {},
    reasoning_effort: "medium",
    enabled: true,
    engine: engine ?? "",
    version: 1,
    created_at: "",
    updated_at: "",
  };
}
