import { hasMark } from "@misty-ui/desktop";

const MCP_MARK_MAP: Record<string, string> = {
  atlassian: "atlassian",
  canva: "canva",
  cloudflare: "cloudflare-color",
  figma: "figma",
  github: "github",
  linear: "linear",
  notion: "notion",
  posthog: "posthog",
  sentry: "sentry",
  stripe: "stripe",
  supabase: "supabase",
  vercel: "vercel",
};

const ENGINE_MARK_MAP: Record<string, string> = {
  claude: "claude-color",
  codex: "codex",
  gemini: "gemini",
  grok: "grok",
  agy: "agy",
  openai: "openai",
  anthropic: "anthropic",
};

export function markForMcp(id: string): string | undefined {
  const key = id.trim().toLowerCase();
  const mapped = MCP_MARK_MAP[key] ?? key;
  return hasMark(mapped) ? mapped : undefined;
}

export function markForEngine(engine?: string | null): string | undefined {
  if (!engine) return undefined;
  const key = engine.trim().toLowerCase();
  const mapped = ENGINE_MARK_MAP[key] ?? `engine:${key}`;
  return hasMark(mapped) ? mapped : hasMark(key) ? key : undefined;
}
