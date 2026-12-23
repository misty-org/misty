import { loadRunEntry } from "@/features/agents";
import { liveAgentName } from "@/shared/lib/live_agents_port";

export interface AppAgent {
  id: string;
  name: string;
}

export async function agentOfRun(runId: string): Promise<AppAgent> {
  const entry = await loadRunEntry(runId).catch(() => null);
  const id = entry?.agentId ?? runId;
  return { id, name: liveAgentName(id) || "Agent" };
}
