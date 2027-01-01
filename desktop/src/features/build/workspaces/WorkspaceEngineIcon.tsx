import { Bot } from "lucide-react";
import { AgentLogo, AgentLogos } from "@misty-ui/desktop";
import { agentIdOf, engineName } from "@misty/agent-kit/engines/engineNames";
import { enginesOf, type BuildThread } from "@features/build/buildThreads";

/** The logo of the agent a chat runs on, or a generic one while no agent is known. */
export function engineIcon(engine?: string | null) {
  return engine ? <AgentLogo agent={agentIdOf(engine)} /> : <Bot />;
}

/** The logos of every agent that worked in a thread, the one in use first. */
export function threadIcon(thread: Pick<BuildThread, "engine" | "engines">) {
  const engines = enginesOf(thread);
  return engines.length > 1 ? (
    <AgentLogos agents={[...new Set(engines.map(agentIdOf))]} />
  ) : (
    engineIcon(engines[0])
  );
}

/** Their names, for a thread more than one agent worked in. */
export const threadAgentNames = (thread: Pick<BuildThread, "engine" | "engines">) => {
  const engines = enginesOf(thread);
  return engines.length > 1 ? [...new Set(engines.map(engineName))].join(", ") : undefined;
};
