import type { AgentProfile } from "@/shared/schemas";

const mostRemembered = 200;
const agents = new Map<string, AgentProfile>();

export function rememberRunAgent(runId: string, agent: AgentProfile) {
  agents.set(runId, agent);
  if (agents.size > mostRemembered) {
    const oldest = agents.keys().next().value;
    if (oldest !== undefined) agents.delete(oldest);
  }
}

export function runAgentOf(runId: string): AgentProfile | undefined {
  return agents.get(runId);
}
