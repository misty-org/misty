import type { EngineId } from "@misty/work/engines/engine_names";

export {
  ENGINE_IDS,
  ENGINE_NAMES,
  OFFERED_ENGINES,
  engineName,
  type EngineId,
} from "@misty/work/engines/engine_names";

export const ENGINE_DOCS_URLS: Record<EngineId, string> = {
  claude: "https://code.claude.com/docs/en/cli-reference",
  codex: "https://learn.chatgpt.com/docs/codex/cli",
  grok: "https://x.ai/cli",
  agy: "https://www.antigravity.google/docs/cli/headless/",
  gemini: "https://github.com/google-gemini/gemini-cli",
};

export const OFFICIAL_EDITABLE_ENGINES: readonly EngineId[] = ["claude", "codex", "grok", "agy"];
