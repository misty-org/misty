import { createPort } from "./seams";

/** The Bots and workspace agents on this computer, by the ID their runs carry. */
export const liveAgentsPort = createPort<{
  list(): { id: string; name: string }[];
  /** Where that agent's chat opens. */
  route(agentId: string): string | undefined;
}>("Live agents");

export const liveAgents = () => liveAgentsPort.maybe()?.list() ?? [];

export const liveAgentName = (agentId: string) =>
  liveAgents().find((agent) => agent.id === agentId)?.name ?? "";
