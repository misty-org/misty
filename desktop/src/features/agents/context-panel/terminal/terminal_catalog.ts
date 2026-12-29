import type { EngineId } from "@/features/engine-config/channels";
import { invoke } from "@/native/invoke";
import { agentAccountId } from "@/features/agents/personal/agent_account";

// What each agent is called, beyond the standard engines. A person can run any of them in an ordinary
// terminal, where Misty names the one it notices. It offers a chat only where `hasChat` says so.
const catalog = [
  { id: "claude-agent-teams", name: "Claude Agent Teams (in-process)" },
  { id: "codebuddy", name: "CodeBuddy" },
  { id: "openclaude", name: "OpenClaude" },
  { id: "autohand", name: "Autohand Code" },
  { id: "ante", name: "Ante" },
  { id: "trae", name: "Trae" },
  { id: "opencode", name: "OpenCode" },
  { id: "opencode2", name: "OpenCode 2" },
  { id: "mimo-code", name: "MiMo Code" },
  { id: "minimax-code", name: "MiniMax Code" },
  { id: "pi", name: "Pi" },
  { id: "omp", name: "OMP" },
  { id: "prime-agent", name: "Prime Agent" },
  { id: "qoder", name: "Qoder CLI" },
  { id: "qoder-cn", name: "Qoder CLI China" },
  { id: "aider", name: "Aider" },
  { id: "goose", name: "Goose" },
  { id: "amp", name: "Amp" },
  { id: "kilo", name: "Kilocode" },
  { id: "kiro", name: "Kiro" },
  { id: "crush", name: "Crush" },
  { id: "aug", name: "Auggie" },
  { id: "cline", name: "Cline" },
  { id: "freebuff", name: "Freebuff" },
  { id: "codebuff", name: "Codebuff" },
  { id: "command-code", name: "Command Code" },
  { id: "continue", name: "Continue" },
  { id: "cursor", name: "Cursor" },
  { id: "droid", name: "Droid" },
  { id: "kimi", name: "Kimi" },
  { id: "mistral-vibe", name: "Mistral Vibe" },
  { id: "qwen-code", name: "Qwen Code" },
  { id: "rovo", name: "Rovo Dev" },
  { id: "hermes", name: "Hermes" },
  { id: "openclaw", name: "OpenClaw" },
  { id: "copilot", name: "GitHub Copilot" },
  { id: "muse", name: "Muse" },
  { id: "dsh", name: "DeepSeek Harness" },
  { id: "zcode", name: "ZCode" },
  { id: "devin", name: "Devin" },
  { id: "jcode", name: "Jcode" },
  { id: "reasonix", name: "Reasonix" },
  { id: "fx", name: "fx" },
] as const;

export type TerminalAgentId = EngineId | (typeof catalog)[number]["id"];
export type InstalledTerminalAgent = { id: TerminalAgentId; name: string };

export const terminalAgentName = (id: string): string | undefined =>
  catalog.find((agent) => agent.id === id)?.name;

export async function listTerminalAgents(scope: string): Promise<InstalledTerminalAgent[]> {
  const ids = await invoke<string[]>("project_terminal_agent_list", {
    account: agentAccountId(),
    modeScope: scope,
  });
  const installed = new Set(ids);
  return catalog.filter(({ id }) => installed.has(id));
}
