import { hasMark, type HubFallbackKind } from "@misty/ui";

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

const CONNECTOR_MARK_MAP: Record<string, string> = {
  slack: "slack",
  discord: "discord",
  lark: "lark",
  google: "google-logo",
  telegram: "telegram",
  whatsapp: "whatsapp",
  teams: "microsoft-teams",
  twilio: "twilio",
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

export function markForConnector(id: string): string | undefined {
  const key = id.trim().toLowerCase();
  const mapped = CONNECTOR_MARK_MAP[key] ?? key;
  return hasMark(mapped) ? mapped : undefined;
}

export function markForEngine(engine?: string | null): string | undefined {
  if (!engine) return undefined;
  const key = engine.trim().toLowerCase();
  const mapped = ENGINE_MARK_MAP[key] ?? `engine:${key}`;
  return hasMark(mapped) ? mapped : hasMark(key) ? key : undefined;
}

export function markForExtension({
  id,
  source,
  tags,
}: {
  id: string;
  source?: string;
  tags?: readonly string[];
}): { mark?: string; fallback: HubFallbackKind } {
  const lowerId = id.toLowerCase();
  const lowerSource = (source ?? "").toLowerCase();
  if (lowerId.startsWith("host:") || lowerSource.includes("herdr")) {
    return { fallback: "terminal" };
  }
  if (lowerId.startsWith("bundled.") || lowerSource === "misty") {
    return { mark: "misty", fallback: "extension" };
  }
  if (tags?.some((t) => t.toLowerCase().includes("theme") || t.toLowerCase().includes("font"))) {
    return { fallback: "theme" };
  }
  if (tags?.some((t) => t.toLowerCase().includes("editor"))) {
    return { fallback: "file" };
  }
  return { fallback: "extension" };
}
