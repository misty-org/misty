import type { ConfigurableEngineId } from "./engines";

export interface ProviderPreset {
  name: string;
  mark?: string;
  baseUrl: string;
  model: string;
  env?: Record<string, string>;
  wireAPI?: "responses" | "chat";
}

export const OFFICIAL_BASE_URL = "https://api.anthropic.com";
export const OFFICIAL_CODEX_BASE_URL = "https://api.openai.com/v1";

export const CLAUDE_MODEL_SLOTS = [
  { slot: "fable", envKey: "ANTHROPIC_DEFAULT_FABLE_MODEL" },
  { slot: "sonnet", envKey: "ANTHROPIC_DEFAULT_SONNET_MODEL" },
  { slot: "opus", envKey: "ANTHROPIC_DEFAULT_OPUS_MODEL" },
  { slot: "haiku", envKey: "ANTHROPIC_DEFAULT_HAIKU_MODEL" },
] as const;
export type ClaudeModelSlot = (typeof CLAUDE_MODEL_SLOTS)[number]["slot"];

function buildDefaultClaudeSettings(): Record<string, unknown> & {
  env: Record<string, string>;
} {
  return {
    alwaysThinkingEnabled: true,
    autoDreamEnabled: true,
    cleanupPeriodDays: 720,
    effortLevel: "xhigh",
    env: {
      ANTHROPIC_AUTH_TOKEN: "",
      ANTHROPIC_BASE_URL: "",
      ANTHROPIC_BETAS: "context-1m-2025-08-07",
      ANTHROPIC_DEFAULT_HAIKU_MODEL: "claude-haiku-4-5-20251001",
      ANTHROPIC_DEFAULT_OPUS_MODEL: "claude-opus-5",
      ANTHROPIC_DEFAULT_SONNET_MODEL: "claude-sonnet-4-6",
      ANTHROPIC_SMALL_FAST_MODEL: "claude-haiku-4-5-20251001",
      CLAUDE_CODE_DISABLE_NONESSENTIAL_TRAFFIC: "1",
      CLAUDE_CODE_EXPERIMENTAL_AGENT_TEAMS: "1",
      CLAUDE_CODE_NEW_INIT: "1",
      DISABLE_ERROR_REPORTING: "1",
      DISABLE_TELEMETRY: "1",
      ENABLE_TOOL_SEARCH: "1",
      MAX_THINKING_TOKENS: "31999",
      MCP_TIMEOUT: "60000",
    },
    hasCompletedOnboarding: true,
    model: "opus",
    skipAutoPermissionPrompt: true,
    teammateMode: "in-process",
    tui: "fullscreen",
  };
}

export function claudeTemplateJson(
  baseUrl: string,
  apiKey: string,
  extraEnv: Record<string, string> = {},
): string {
  const config = buildDefaultClaudeSettings();
  config.env.ANTHROPIC_BASE_URL = baseUrl;
  config.env.ANTHROPIC_AUTH_TOKEN = apiKey;
  for (const [key, val] of Object.entries(extraEnv)) {
    config.env[key] = val;
  }
  return JSON.stringify(config, null, 2);
}

const tomlString = (value: string): string => JSON.stringify(value);

export function buildCodexConfigToml(
  providerName: string,
  baseUrl: string,
  model: string,
  wireAPI: "responses" | "chat" = "responses",
  providerId = "custom",
): string {
  return `model = ${tomlString(model)}
model_reasoning_effort = "high"
model_provider = ${tomlString(providerId)}

[model_providers.${providerId}]
base_url = ${tomlString(baseUrl)}
name = ${tomlString(providerName)}
requires_openai_auth = true
wire_api = ${tomlString(wireAPI)}`;
}

export const DEFAULT_CODEX_AUTH_JSON = `{
  "OPENAI_API_KEY": ""
}`;

export const OFFICIAL_CODEX_CONFIG_TOML = buildCodexConfigToml(
  "openai",
  OFFICIAL_CODEX_BASE_URL,
  "gpt-5.1-codex",
  "responses",
  "openai",
);

export function tomlBaseUrl(toml: string): string {
  return toml.match(/^\s*base_url\s*=\s*"([^"]*)"/m)?.[1] ?? "";
}

export function withTomlBaseUrl(toml: string, url: string): string {
  const line = `base_url = ${tomlString(url)}`;
  if (/^[ \t]*base_url[ \t]*=/m.test(toml))
    return toml.replace(/^([ \t]*)base_url[ \t]*=.*$/m, (_, indent: string) => indent + line);
  return toml.replace(
    /^([ \t]*\[model_providers\.[^\]\n]+\][ \t]*)$/m,
    (table: string) => `${table}\n${line}`,
  );
}

export function tomlModel(toml: string): string {
  return toml.match(/^\s*model\s*=\s*"([^"]+)"/m)?.[1] ?? "";
}

export function authJsonAPIKey(authJson: string): string {
  try {
    const parsed: unknown = JSON.parse(authJson);
    if (parsed && typeof parsed === "object") {
      const key = (parsed as Record<string, unknown>).OPENAI_API_KEY;
      return typeof key === "string" ? key : "";
    }
  } catch {}
  return "";
}

export const PRESETS: Partial<Record<ConfigurableEngineId, ProviderPreset[]>> = {
  claude: [
    {
      name: "API Route",
      baseUrl: "https://global.api-route.com",
      model: "claude-fable-5-1",
      env: {
        ANTHROPIC_DEFAULT_FABLE_MODEL: "claude-fable-5-1",
        ANTHROPIC_DEFAULT_HAIKU_MODEL: "claude-haiku-4-5",
        ANTHROPIC_DEFAULT_SONNET_MODEL: "claude-sonnet-5",
        ANTHROPIC_DEFAULT_OPUS_MODEL: "claude-opus-5",
      },
    },
    {
      name: "Zhipu GLM",
      mark: "zhipu-color",
      baseUrl: "https://open.bigmodel.cn/api/anthropic",
      model: "glm-5.2",
      env: {
        ANTHROPIC_DEFAULT_FABLE_MODEL: "glm-5.2",
        ANTHROPIC_DEFAULT_HAIKU_MODEL: "glm-5.2",
        ANTHROPIC_DEFAULT_SONNET_MODEL: "glm-5.2",
        ANTHROPIC_DEFAULT_OPUS_MODEL: "glm-5.2",
      },
    },
    {
      name: "Kimi",
      mark: "kimi",
      baseUrl: "https://api.moonshot.cn/anthropic",
      model: "kimi-k3",
      env: {
        ANTHROPIC_DEFAULT_FABLE_MODEL: "kimi-k3",
        ANTHROPIC_DEFAULT_HAIKU_MODEL: "kimi-k3",
        ANTHROPIC_DEFAULT_SONNET_MODEL: "kimi-k3",
        ANTHROPIC_DEFAULT_OPUS_MODEL: "kimi-k3",
      },
    },
    {
      name: "Kimi Coding",
      mark: "kimi",
      baseUrl: "https://api.kimi.com/coding/",
      model: "kimi-k3",
      env: {
        ANTHROPIC_DEFAULT_FABLE_MODEL: "kimi-k3",
        ANTHROPIC_DEFAULT_HAIKU_MODEL: "kimi-k3",
        ANTHROPIC_DEFAULT_SONNET_MODEL: "kimi-k3",
        ANTHROPIC_DEFAULT_OPUS_MODEL: "kimi-k3",
        CLAUDE_CODE_MAX_CONTEXT_TOKENS: "262144",
        CLAUDE_CODE_AUTO_COMPACT_WINDOW: "262144",
      },
    },
    {
      name: "DeepSeek",
      mark: "deepseek-color",
      baseUrl: "https://api.deepseek.com/anthropic",
      model: "deepseek-v4-pro[1m]",
      env: {
        ANTHROPIC_DEFAULT_FABLE_MODEL: "deepseek-v4-pro[1m]",
        ANTHROPIC_DEFAULT_HAIKU_MODEL: "deepseek-v4-flash",
        ANTHROPIC_DEFAULT_SONNET_MODEL: "deepseek-v4-pro[1m]",
        ANTHROPIC_DEFAULT_OPUS_MODEL: "deepseek-v4-pro[1m]",
        CLAUDE_CODE_EFFORT_LEVEL: "max",
      },
    },
    {
      name: "MiniMax",
      mark: "minimax-color",
      baseUrl: "https://api.minimaxi.com/anthropic",
      model: "MiniMax-M2.1",
      env: {
        API_TIMEOUT_MS: "3000000",
        CLAUDE_CODE_DISABLE_NONESSENTIAL_TRAFFIC: "1",
        ANTHROPIC_DEFAULT_FABLE_MODEL: "MiniMax-M2.1",
        ANTHROPIC_DEFAULT_HAIKU_MODEL: "MiniMax-M2.1",
        ANTHROPIC_DEFAULT_SONNET_MODEL: "MiniMax-M2.1",
        ANTHROPIC_DEFAULT_OPUS_MODEL: "MiniMax-M2.1",
      },
    },
    {
      name: "Xiaomi MiMo",
      mark: "xiaomimimo",
      baseUrl: "https://api.xiaomimimo.com/anthropic",
      model: "mimo-v2.5-pro",
      env: {
        ANTHROPIC_DEFAULT_FABLE_MODEL: "mimo-v2.5-pro",
        ANTHROPIC_DEFAULT_HAIKU_MODEL: "mimo-v2.5-pro",
        ANTHROPIC_DEFAULT_SONNET_MODEL: "mimo-v2.5-pro",
        ANTHROPIC_DEFAULT_OPUS_MODEL: "mimo-v2.5-pro",
      },
    },
    {
      name: "Xiaomi MiMo Plan",
      mark: "xiaomimimo",
      baseUrl: "https://token-plan-cn.xiaomimimo.com/anthropic",
      model: "mimo-v2.5-pro",
      env: {
        ANTHROPIC_DEFAULT_FABLE_MODEL: "mimo-v2.5-pro",
        ANTHROPIC_DEFAULT_HAIKU_MODEL: "mimo-v2.5-pro",
        ANTHROPIC_DEFAULT_SONNET_MODEL: "mimo-v2.5-pro",
        ANTHROPIC_DEFAULT_OPUS_MODEL: "mimo-v2.5-pro",
      },
    },
    {
      name: "Bailian",
      mark: "bailian-color",
      baseUrl: "https://dashscope.aliyuncs.com/apps/anthropic",
      model: "",
    },
    {
      name: "Bailian Coding",
      mark: "bailian-color",
      baseUrl: "https://coding.dashscope.aliyuncs.com/apps/anthropic",
      model: "",
    },
    {
      name: "LongCat",
      mark: "longcat-color",
      baseUrl: "https://api.longcat.chat/anthropic",
      model: "LongCat-2.0",
      env: {
        ANTHROPIC_DEFAULT_FABLE_MODEL: "LongCat-2.0",
        ANTHROPIC_DEFAULT_HAIKU_MODEL: "LongCat-2.0",
        ANTHROPIC_DEFAULT_SONNET_MODEL: "LongCat-2.0",
        ANTHROPIC_DEFAULT_OPUS_MODEL: "LongCat-2.0",
        CLAUDE_CODE_MAX_OUTPUT_TOKENS: "131072",
        CLAUDE_CODE_DISABLE_NONESSENTIAL_TRAFFIC: "1",
      },
    },
    {
      name: "OpenCode Go",
      mark: "opencode",
      baseUrl: "https://opencode.ai/zen/go",
      model: "deepseek-v4-flash",
      env: {
        ANTHROPIC_DEFAULT_FABLE_MODEL: "deepseek-v4-flash",
        ANTHROPIC_DEFAULT_HAIKU_MODEL: "deepseek-v4-flash",
        ANTHROPIC_DEFAULT_SONNET_MODEL: "deepseek-v4-flash",
        ANTHROPIC_DEFAULT_OPUS_MODEL: "deepseek-v4-flash",
      },
    },
    {
      name: "OpenRouter",
      mark: "openrouter-color",
      baseUrl: "https://openrouter.ai/api",
      model: "anthropic/claude-sonnet-4.5",
      env: {
        ANTHROPIC_DEFAULT_FABLE_MODEL: "anthropic/claude-fable-5",
        ANTHROPIC_DEFAULT_HAIKU_MODEL: "anthropic/claude-haiku-4.5",
        ANTHROPIC_DEFAULT_SONNET_MODEL: "anthropic/claude-sonnet-4.5",
        ANTHROPIC_DEFAULT_OPUS_MODEL: "anthropic/claude-opus-4.5",
      },
    },
    {
      name: "Hugging Face",
      mark: "huggingface-color",
      baseUrl: "https://router.huggingface.co",
      model: "Qwen/Qwen3-Coder-480B-A35B-Instruct",
    },
    {
      name: "Requesty",
      baseUrl: "https://router.requesty.ai",
      model: "anthropic/claude-sonnet-4-5",
      env: {
        ANTHROPIC_DEFAULT_FABLE_MODEL: "anthropic/claude-fable-5",
        ANTHROPIC_DEFAULT_HAIKU_MODEL: "anthropic/claude-haiku-4-5",
        ANTHROPIC_DEFAULT_SONNET_MODEL: "anthropic/claude-sonnet-4-5",
        ANTHROPIC_DEFAULT_OPUS_MODEL: "anthropic/claude-opus-4-5",
      },
    },
  ],
  grok: [
    { name: "xAI Official", mark: "xai", baseUrl: "https://api.x.ai/v1", model: "grok-build" },
  ],
  codex: [
    {
      name: "API Route",
      baseUrl: "https://global.api-route.com/v1",
      model: "gpt-6.1-sol",
      wireAPI: "responses",
    },
    {
      name: "Zhipu GLM",
      mark: "zhipu-color",
      baseUrl: "https://open.bigmodel.cn/api/coding/paas/v4",
      model: "glm-5.2",
      wireAPI: "chat",
    },
    {
      name: "Kimi",
      mark: "kimi",
      baseUrl: "https://api.moonshot.cn/v1",
      model: "kimi-k3",
      wireAPI: "chat",
    },
    {
      name: "Kimi Coding",
      mark: "kimi",
      baseUrl: "https://api.kimi.com/coding/v1",
      model: "kimi-k3",
      wireAPI: "chat",
    },
    {
      name: "DeepSeek",
      mark: "deepseek-color",
      baseUrl: "https://api.deepseek.com",
      model: "deepseek-v4-flash",
      wireAPI: "chat",
    },
    {
      name: "MiniMax",
      mark: "minimax-color",
      baseUrl: "https://api.minimaxi.com/v1",
      model: "MiniMax-M3",
      wireAPI: "chat",
    },
    {
      name: "Xiaomi MiMo",
      mark: "xiaomimimo",
      baseUrl: "https://api.xiaomimimo.com/v1",
      model: "mimo-v2.5-pro",
      wireAPI: "chat",
    },
    {
      name: "Bailian Coding",
      mark: "bailian-color",
      baseUrl: "https://coding.dashscope.aliyuncs.com/v1",
      model: "qwen3-coder-plus",
      wireAPI: "chat",
    },
    {
      name: "LongCat",
      mark: "longcat-color",
      baseUrl: "https://api.longcat.chat/openai/v1",
      model: "LongCat-2.0",
      wireAPI: "chat",
    },
    {
      name: "OpenCode Go",
      mark: "opencode",
      baseUrl: "https://opencode.ai/zen/go/v1",
      model: "glm-5.2",
      wireAPI: "chat",
    },
    {
      name: "OpenRouter",
      mark: "openrouter-color",
      baseUrl: "https://openrouter.ai/api/v1",
      model: "",
      wireAPI: "chat",
    },
    {
      name: "Hugging Face",
      mark: "huggingface-color",
      baseUrl: "https://router.huggingface.co/v1",
      model: "Qwen/Qwen3-Coder-480B-A35B-Instruct",
      wireAPI: "chat",
    },
    { name: "Requesty", baseUrl: "https://router.requesty.ai/v1", model: "", wireAPI: "chat" },
  ],
  openrouter: [
    {
      name: "OpenRouter",
      mark: "openrouter-color",
      baseUrl: "https://openrouter.ai/api/v1",
      model: "anthropic/claude-sonnet-4.5",
    },
  ],
  huggingface: [
    {
      name: "Hugging Face Inference",
      mark: "huggingface-color",
      baseUrl: "https://router.huggingface.co/v1",
      model: "Qwen/Qwen3-Coder-480B-A35B-Instruct",
    },
  ],
  amp: [
    {
      name: "Amp",
      mark: "amp-color",
      baseUrl: "https://ampcode.com",
      model: "default",
    },
  ],
  reasonix: [
    {
      name: "Reasonix",
      mark: "reasonix",
      baseUrl: "https://api.deepseek.com/v1",
      model: "deepseek-reasoner",
    },
  ],
};

export function findMatchedPreset(
  presets: ProviderPreset[],
  baseUrl: string,
): ProviderPreset | undefined {
  return presets.find((p) => p.baseUrl === baseUrl && p.baseUrl !== "");
}

export function isOfficialAnthropicEndpoint(baseUrl: string): boolean {
  const normalized = baseUrl.trim().toLowerCase();
  if (normalized === "") return true;
  try {
    return new URL(normalized).hostname === "api.anthropic.com";
  } catch {
    return false;
  }
}
