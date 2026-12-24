// Interactive terminal agents do not become structured chat engines.
import {
  listTerminalAgents,
  type InstalledTerminalAgent,
  type TerminalAgentId,
} from "@/features/agents";
import { hasChat } from "@misty/work/engines/engine_names";
import { ENGINE_NAMES, OFFERED_ENGINES } from "@/features/engine-config/channels";
import { geminiRequirement, supportedGemini } from "@/features/engine-config/gemini";

export async function availableTerminalAgents(scope: string) {
  if (!scope) return [];
  try {
    return await listTerminalAgents(scope);
  } catch {
    // Older hosts know only the original engine inventory. Never guess an executable.
    return [];
  }
}

interface EngineInfo {
  id: string;
  installed: boolean;
  version?: string | null;
}
interface Agent {
  id: TerminalAgentId;
  name: string;
  installed: boolean;
  version?: string | null;
  unavailable?: string;
  /** It works only in its own terminal, so a chat with it can't start. */
  terminalOnly?: boolean;
}
export function workspaceAgents(
  engines: readonly EngineInfo[] | undefined,
  extras: readonly InstalledTerminalAgent[],
): Agent[] {
  const standard = OFFERED_ENGINES.map((id) => {
    const info = engines?.find((engine) => engine.id === id);
    return {
      id,
      name: ENGINE_NAMES[id],
      installed: !!info?.installed,
      version: info?.version,
      unavailable:
        id === "gemini" && info?.installed && !supportedGemini(info.version)
          ? geminiRequirement
          : undefined,
    };
  });
  return [
    ...standard,
    ...extras.map(({ id, name }) => ({ id, name, installed: true, terminalOnly: !hasChat(id) })),
  ].sort((a, b) => Number(b.installed) - Number(a.installed));
}
