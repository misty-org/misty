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

/** Every agent whose turns Misty reads itself. The others work only in their own terminal. */
const CHAT_ENGINES: ReadonlySet<string> = new Set([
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
]);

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

/** Whether Misty can hold a chat with this agent, instead of only showing its terminal. */
export const hasChat = (engine: string): boolean => CHAT_ENGINES.has(agentIdOf(engine));

export const engineName = (id: string): string => ENGINE_NAMES[id as EngineId] ?? id;
