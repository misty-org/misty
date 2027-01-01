import { liveAgents } from "@shared/lib/liveAgentsPort";
import {
  localSiteGrants,
  namedGrants,
  revokeAgentSiteGrants,
  revokeSiteGrant,
} from "./localSiteGrants";

export interface AgentGrant {
  id: string;
  agent_id: string;
  agent_name: string;
  action: string;
  scope_kind: string;
  scope_id: string;
  label: string;
  created_at: string;
  last_used_at?: string;
  use_count: number;
}

export const grantsAPI = {
  list: async () => {
    const names = new Map(liveAgents().map((agent) => [agent.id, agent.name]));
    return { grants: namedGrants(await localSiteGrants(), names) };
  },
  revoke: revokeSiteGrant,
  revokeAll: revokeAgentSiteGrants,
};

export function groupGrants(grants: AgentGrant[]) {
  const groups = new Map<string, { agentId: string; agentName: string; grants: AgentGrant[] }>();
  for (const grant of grants) {
    const group = groups.get(grant.agent_id) ?? {
      agentId: grant.agent_id,
      agentName: grant.agent_name || "Agent",
      grants: [],
    };
    group.grants.push(grant);
    groups.set(grant.agent_id, group);
  }
  return [...groups.values()].sort((a, b) => a.agentName.localeCompare(b.agentName));
}

export function lastUsedText(grant: Pick<AgentGrant, "last_used_at">, now = Date.now()) {
  if (!grant.last_used_at) return "Not used yet";
  const days = Math.floor((now - Date.parse(grant.last_used_at)) / 86_400_000);
  if (days <= 0) return "Last used today";
  if (days === 1) return "Last used yesterday";
  return `Last used ${days} days ago`;
}
