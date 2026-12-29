import { Bot } from "lucide-react";
import { AgentLogo } from "@misty/ui";
import { agentIdOf } from "@misty/work/engines/engine_names";

/** The logo of the agent a chat runs on, or a generic one while no agent is known. */
export function engineIcon(engine?: string | null) {
  return engine ? <AgentLogo agent={agentIdOf(engine)} /> : <Bot />;
}
