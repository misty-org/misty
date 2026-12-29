export const ENGINE_IDS = ["claude", "codex", "grok", "agy", "gemini"] as const;
export type EngineId = (typeof ENGINE_IDS)[number];

export const OFFERED_ENGINES: readonly EngineId[] = ["claude", "codex", "agy", "grok", "gemini"];

export const ENGINE_NAMES: Record<EngineId, string> = {
  claude: "Claude Code",
  codex: "Codex",
  grok: "Grok CLI",
  agy: "Antigravity",
  gemini: "Gemini CLI",
};

/** Every agent whose turns Misty reads itself. It starts no others. */
export const CHAT_ENGINES: ReadonlySet<string> = new Set([
  ...ENGINE_IDS,
  "opencode",
  "cursor",
  "kiro",
  "fx",
  "pi",
  "copilot",
  "droid",
  "qwen-code",
  "kimi",
  "goose",
  "codebuddy",
  "omp",
  "cline",
  "kilo",
  "devin",
  "hermes",
  "aug",
  "mimo-code",
  "dsh",
  "qoder-cn",
  "opencode2",
  "crush",
  "minimax-code",
  "ante",
  "autohand",
  "command-code",
  "mistral-vibe",
  "qoder",
]);

/** What the agents beyond the standard ones are called. */
const OTHER_NAMES: Readonly<Record<string, string>> = {
  opencode: "OpenCode",
  cursor: "Cursor",
  kiro: "Kiro",
  pi: "Pi",
  copilot: "GitHub Copilot",
  fx: "fx",
  droid: "Droid",
  "qwen-code": "Qwen Code",
  kimi: "Kimi",
  goose: "Goose",
  codebuddy: "CodeBuddy",
  omp: "OMP",
  cline: "Cline",
  kilo: "Kilocode",
  devin: "Devin",
  hermes: "Hermes",
  aug: "Auggie",
  "mimo-code": "MiMo Code",
  dsh: "DeepSeek Harness",
  "qoder-cn": "Qoder CLI China",
  opencode2: "OpenCode 2",
  crush: "Crush",
  "minimax-code": "MiniMax Code",
  ante: "Ante",
  autohand: "Autohand Code",
  "command-code": "Command Code",
  "mistral-vibe": "Mistral Vibe",
  qoder: "Qoder CLI",
};

/** Names a running program reports, where they differ from the agent's own ID. */
const REPORTED_IDS: Readonly<Record<string, string>> = {
  "claude-code": "claude",
  qodercli: "qoder",
  qwen: "qwen-code",
};

export function agentIdOf(reported: string): string {
  const id = reported.trim().toLowerCase();
  return REPORTED_IDS[id] ?? id;
}

/** Whether Misty can hold a chat with this agent. One without a chat can't be started from a workspace. */
export const hasChat = (engine: string): boolean => CHAT_ENGINES.has(agentIdOf(engine));

export function engineName(id: string): string {
  const agent = agentIdOf(id);
  return ENGINE_NAMES[agent as EngineId] ?? OTHER_NAMES[agent] ?? id;
}
