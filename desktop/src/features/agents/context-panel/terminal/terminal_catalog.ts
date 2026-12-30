import { engineName } from "@misty/work/engines/engine_names";
import type { EngineId } from "@/features/engine-config/channels";
import { invoke } from "@/native/invoke";
import { agentAccountId } from "@/features/agents/personal/agent_account";

// The agents beyond the standard engines. A person can run any of them in an ordinary terminal,
// where Misty names the one it notices. It offers a chat only where `hasChat` says so.
const catalog = [
  "claude-agent-teams",
  "codebuddy",
  "openclaude",
  "autohand",
  "ante",
  "trae",
  "opencode",
  "opencode2",
  "mimo-code",
  "minimax-code",
  "pi",
  "omp",
  "prime-agent",
  "qoder",
  "qoder-cn",
  "aider",
  "goose",
  "amp",
  "kilo",
  "kiro",
  "crush",
  "aug",
  "cline",
  "freebuff",
  "codebuff",
  "command-code",
  "continue",
  "cursor",
  "droid",
  "kimi",
  "mistral-vibe",
  "qwen-code",
  "rovo",
  "hermes",
  "openclaw",
  "copilot",
  "muse",
  "dsh",
  "zcode",
  "devin",
  "jcode",
  "reasonix",
  "openrouter",
  "huggingface",
  "fx",
] as const;

export type TerminalAgentId = EngineId | (typeof catalog)[number];
export type InstalledTerminalAgent = { id: TerminalAgentId; name: string };

export async function listTerminalAgents(scope: string): Promise<InstalledTerminalAgent[]> {
  const ids = await invoke<string[]>("project_terminal_agent_list", {
    account: agentAccountId(),
    modeScope: scope,
  });
  const installed = new Set(ids);
  return catalog.filter((id) => installed.has(id)).map((id) => ({ id, name: engineName(id) }));
}
