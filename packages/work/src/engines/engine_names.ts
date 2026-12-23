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

export const engineName = (id: string): string => ENGINE_NAMES[id as EngineId] ?? id;
