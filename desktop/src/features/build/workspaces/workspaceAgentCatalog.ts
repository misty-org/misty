import {
  listTerminalAgents,
  type InstalledTerminalAgent,
  type TerminalAgentId,
} from "@features/agents";
import { hasChat } from "@misty/agent-kit/engines/engineNames";
import { ENGINE_NAMES, OFFERED_ENGINES } from "@features/agents/engine-config/channels";
import { geminiRequirement, supportedGemini } from "@features/agents/engine-config/gemini";

/** The installed agents beyond the standard engines. Misty only offers one it can chat with. */
export async function availableExtraAgents(scope: string) {
  if (!scope) return [];
  try {
    return (await listTerminalAgents(scope)).filter((agent) => hasChat(agent.id));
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
  return [...standard, ...extras.map(({ id, name }) => ({ id, name, installed: true }))].sort(
    (a, b) => Number(b.installed) - Number(a.installed),
  );
}
