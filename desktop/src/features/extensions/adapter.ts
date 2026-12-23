export const MISTY_EXTENSION_SCHEMA_VERSION = 1 as const;

export type ExtensionKind = "mcp" | "skill";

export type ExtensionSourceFormat =
  | "misty-manifest"
  | "claude-marketplace"
  | "claude-plugin"
  | "mcp-json"
  | "mcp-registry-server"
  | "skill-markdown"
  | "unknown";

export type McpTransportConfig =
  | {
      type: "http" | "sse";
      url: string;
      headers?: Record<string, string>;
    }
  | {
      type: "stdio";
      command: string;
      args?: string[];
      env?: Record<string, string>;
    };

export interface MistyExtensionBase {
  id: string;
  name: string;
  description: string;
  version: string;
  publisher?: string;
  homepage?: string;
  iconUrl?: string;
  sourceFormat: ExtensionSourceFormat;
  sourcePath?: string;
  tags?: string[];
}

export interface MistyMcpExtension extends MistyExtensionBase {
  kind: "mcp";
  transport: McpTransportConfig;
}

export interface MistySkillExtension extends MistyExtensionBase {
  kind: "skill";
  /** Repo-relative path to the skill folder or SKILL.md file. */
  path: string;
  rawUrl?: string;
  /** Pinned SKILL.md text stored in SQLite when fetched from GitHub. */
  content?: string;
  sha256?: string;
}

export type MistyExtension = MistyMcpExtension | MistySkillExtension;

export interface MistyExtensionManifest {
  schemaVersion: typeof MISTY_EXTENSION_SCHEMA_VERSION;
  id: string;
  name: string;
  repoUrl: string;
  description?: string;
  detectedFormat: ExtensionSourceFormat;
  extensions: MistyExtension[];
}

/**
 * Generates a short prompt users can hand to an AI when a GitHub repository
 * doesn't follow one of Misty's built-in formats, turning it into a valid
 * `misty-extensions.json` compatible with our universal adapter.
 */
export function buildCompatibilityPrompt(repoUrl: string): string {
  return `Convert the repository ${repoUrl} into a valid Misty Extension manifest named misty-extensions.json matching this schema:

{
  "schemaVersion": 1,
  "id": "owner/repo",
  "name": "Human-readable name",
  "repoUrl": "${repoUrl}",
  "description": "Short summary",
  "extensions": [
    {
      "id": "unique-id",
      "kind": "mcp",
      "name": "Server name",
      "description": "What it does",
      "version": "1.0.0",
      "transport": {
        "type": "http",
        "url": "https://example.com/mcp"
      }
    },
    {
      "id": "unique-skill-id",
      "kind": "skill",
      "name": "Skill name",
      "description": "What it does",
      "version": "1.0.0",
      "path": "skills/my-skill/SKILL.md"
    }
  ]
}

Rules:
- Use "type": "http" | "sse" with "url" for remote MCP servers, or "type": "stdio" with "command", optional "args", and optional "env" for local CLI MCP servers.
- Include every SKILL.md file in the repo as a "kind": "skill" entry with its repo-relative "path".
- Output only valid JSON with no markdown fences or extra text.`;
}

export function slugifyId(input: string): string {
  const cleaned = input
    .toLowerCase()
    .replace(/[^a-z0-9/_-]+/g, "-")
    .replace(/-+/g, "-")
    .replace(/^-|-$/g, "");
  return cleaned || "extension";
}

export function repoLabelFromUrl(repoUrl: string): { id: string; name: string } {
  const trimmed = repoUrl
    .trim()
    .replace(/^https?:\/\//i, "")
    .replace(/^github\.com\//i, "")
    .replace(/\.git$/i, "")
    .replace(/\/+$/, "");
  const parts = trimmed.split("/").filter(Boolean);
  if (parts.length >= 2) {
    const id = `${parts[0]}/${parts[1]}`;
    return { id, name: parts[1] };
  }
  const fallback = parts[0] || "custom-repo";
  return { id: slugifyId(fallback), name: fallback };
}
