import { agentIdOf } from "@misty/work/engines/engine_names";
import { terminalAgentName } from "@/features/agents/context-panel/terminal/terminal_catalog";
import { ENGINE_NAMES, type EngineId } from "@/features/engine-config/channels";

export function engineDisplayName(engine: string): string {
  return ENGINE_NAMES[engine as EngineId] ?? terminalAgentName(agentIdOf(engine)) ?? engine;
}
