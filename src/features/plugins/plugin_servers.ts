// Uses Orca's reviewed contribution schema, with a separate per-CLI consent step.
// Importing a manifest, rolling back and enabling never touch external CLI files.
import {
  pluginMcpServerTool,
  type PluginMcpServerContribution as Server,
} from "@plugin-protocol/plugins/contributions/plugin-mcp-server-contribution";
import type { McpInventory, McpAddRequest } from "@/features/engine-config/mcp";

const clis: Record<string, string> = {
  claude: "Claude Code",
  codex: "Codex",
  grok: "Grok",
  agy: "Antigravity",
};

export function serverIssue(server: Server) {
  if (server.name.toLowerCase() === "misty") return "Misty manages its own MCP server.";
  const values = [
    server.url,
    server.command,
    ...(server.args ?? []),
    ...Object.values(server.env ?? {}),
  ];
  if (values.some((v) => v && /[\p{Cc}\p{Cf}\p{Zl}\p{Zp}]/u.test(v)))
    return "Server details contain hidden control characters.";
  if (server.command?.startsWith("-")) return "A server command cannot start with a dash.";
  if (server.url) {
    const url = new URL(server.url);
    if (url.username || url.password || url.search || url.hash)
      return "Use an MCP address without credentials, query parameters or fragments.";
    if (url.protocol !== "https:" && !["localhost", "127.0.0.1", "[::1]"].includes(url.hostname))
      return "Use HTTPS for external MCP addresses.";
  }
  if (
    Object.keys(server.env ?? {}).some((key) =>
      /key|token|secret|password|auth|credential/i.test(key),
    ) ||
    server.args?.some((arg) =>
      /^--?(?:api[-_]?key|token|secret|password|auth|credential)(?:=|$)/i.test(arg),
    )
  )
    return "Keep credentials out of plugin files. Configure sign-in in your CLI.";
  return undefined;
}

export function serverRequest(server: Server, engine: string): McpAddRequest {
  const tool = pluginMcpServerTool(server);
  if (serverIssue(server) || !Object.hasOwn(clis, engine)) throw Error("Server unavailable.");
  return {
    engine,
    name: tool.name,
    ifAbsent: true,
    headers: [],
    target:
      "url" in tool
        ? { transport: "http", url: tool.url }
        : { transport: "stdio", command: tool.command, args: tool.args ?? [] },
    env: "env" in tool ? Object.entries(tool.env ?? {}) : [],
  };
}

export function serverChoices(inventory: McpInventory, name: string) {
  return inventory.engines.flatMap(({ available, support, id, config }) => {
    if (!available || support !== "native" || !Object.hasOwn(clis, id)) return [];
    const exists = config.entries.some((item) => item.name.toLowerCase() === name.toLowerCase());
    return [
      {
        id,
        label: clis[id],
        reason: config.errors.length
          ? "Configuration unavailable"
          : exists
            ? "Name in use"
            : undefined,
      },
    ];
  });
}

export function personalLibrary(scope: string) {
  try {
    const parts = JSON.parse(scope);
    return (
      Array.isArray(parts) &&
      parts.length === 3 &&
      typeof parts[0] === "string" &&
      !!parts[0] &&
      typeof parts[1] === "string" &&
      parts[2] === null
    );
  } catch {
    return false;
  }
}
