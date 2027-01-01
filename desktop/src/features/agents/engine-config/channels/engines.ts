import {
  ENGINE_DOCS_URLS,
  ENGINE_IDS,
  ENGINE_NAMES,
  OFFERED_ENGINES,
  engineName,
  engineSpec,
  supportsAccountProfiles,
  type EngineId,
  type ProfileCapableEngineId,
} from "@misty/agent-kit/engines/engineNames";

export {
  ENGINE_DOCS_URLS,
  ENGINE_IDS,
  ENGINE_NAMES,
  OFFERED_ENGINES,
  engineName,
  engineSpec,
  supportsAccountProfiles,
  type EngineId,
  type ProfileCapableEngineId,
};

export type ConfigurableEngineId = string;

export const OFFICIAL_EDITABLE_ENGINES: readonly EngineId[] = ["claude", "codex", "grok", "agy"];

/** Additional coding agents surfaced in Settings › Providers / Channels alongside the standard five. */
export const EXTRA_PROVIDER_ENGINES: readonly string[] = [
  "muse",
  "amp",
  "reasonix",
  "openrouter",
  "huggingface",
  "opencode",
  "cursor",
  "copilot",
  "droid",
  "kiro",
  "qwen-code",
  "kimi",
  "pi",
  "omp",
  "kilo",
  "cline",
  "devin",
  "hermes",
  "command-code",
];
