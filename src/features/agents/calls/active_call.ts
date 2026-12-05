import type { AgentProfile } from "@/shared/schemas";

export interface ActiveCallAgents {
  bring(profile: AgentProfile): void;
  has(agentId: string): boolean;
}

let active: ActiveCallAgents | null = null;

export function setActiveCallAgents(next: ActiveCallAgents | null) {
  active = next;
}

export function activeCallAgents(): ActiveCallAgents | null {
  return active;
}
