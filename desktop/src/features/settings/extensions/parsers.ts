import {
  MISTY_EXTENSION_SCHEMA_VERSION,
  repoLabelFromUrl,
  slugifyId,
  type ExtensionSourceFormat,
  type McpTransportConfig,
  type MistyExtension,
  type MistyExtensionManifest,
} from "./adapter";

type JsonObject = Record<string, unknown>;

function isObject(value: unknown): value is JsonObject {
  return typeof value === "object" && value !== null && !Array.isArray(value);
}

function asString(value: unknown): string | undefined {
  return typeof value === "string" && value.trim().length > 0 ? value.trim() : undefined;
}

function asStringArray(value: unknown): string[] | undefined {
  if (!Array.isArray(value)) return undefined;
  const out = value.filter((item): item is string => typeof item === "string");
  return out.length > 0 ? out : undefined;
}

function asStringRecord(value: unknown): Record<string, string> | undefined {
  if (!isObject(value)) return undefined;
  const out: Record<string, string> = {};
  for (const [k, v] of Object.entries(value)) {
    if (typeof v === "string") out[k] = v;
    else if (typeof v === "number" || typeof v === "boolean") out[k] = String(v);
  }
  return Object.keys(out).length > 0 ? out : undefined;
}

function parseMcpTransport(raw: unknown): McpTransportConfig | undefined {
  if (!isObject(raw)) return undefined;
  const url = asString(raw.url);
  const type = asString(raw.type)?.toLowerCase();
  if (url) {
    return {
      type: type === "sse" ? "sse" : "http",
      url,
      headers: asStringRecord(raw.headers),
    };
  }
  const command = asString(raw.command);
  if (command) {
    return {
      type: "stdio",
      command,
      args: asStringArray(raw.args),
      env: asStringRecord(raw.env),
    };
  }
  return undefined;
}

function emptyManifest(
  repoUrl: string,
  detectedFormat: ExtensionSourceFormat,
  extensions: MistyExtension[],
  overrides?: Partial<Pick<MistyExtensionManifest, "id" | "name" | "description">>,
): MistyExtensionManifest {
  const repo = repoLabelFromUrl(repoUrl);
  return {
    schemaVersion: MISTY_EXTENSION_SCHEMA_VERSION,
    id: overrides?.id ?? repo.id,
    name: overrides?.name ?? repo.name,
    repoUrl,
    description: overrides?.description,
    detectedFormat,
    extensions,
  };
}

/** 1. Native Misty manifest (`misty-extensions.json` / `index.json`). */
export function parseMistyManifest(raw: unknown, repoUrl: string): MistyExtensionManifest | null {
  if (!isObject(raw) || raw.schemaVersion !== 1 || !Array.isArray(raw.extensions)) {
    return null;
  }
  const extensions: MistyExtension[] = [];
  for (const item of raw.extensions) {
    if (!isObject(item)) continue;
    const name = asString(item.name);
    const kind = asString(item.kind);
    if (!name || !kind) continue;
    const base = {
      id: asString(item.id) ?? slugifyId(name),
      name,
      description: asString(item.description) ?? "",
      version: asString(item.version) ?? "0.0.0",
      publisher: asString(item.publisher),
      homepage: asString(item.homepage),
      iconUrl: asString(item.iconUrl),
      sourceFormat: "misty-manifest" as const,
      sourcePath: asString(item.sourcePath),
      tags: asStringArray(item.tags),
    };
    if (kind === "mcp") {
      const transport = parseMcpTransport(item.transport);
      if (transport) extensions.push({ ...base, kind: "mcp", transport });
    } else if (kind === "skill") {
      const path = asString(item.path);
      if (path) {
        extensions.push({ ...base, kind: "skill", path, rawUrl: asString(item.rawUrl) });
      }
    }
  }
  return emptyManifest(repoUrl, "misty-manifest", extensions, {
    id: asString(raw.id),
    name: asString(raw.name),
    description: asString(raw.description),
  });
}

/** 2. Claude Code marketplace (`.claude-plugin/marketplace.json`). */
export function parseClaudeMarketplace(
  raw: unknown,
  repoUrl: string,
): MistyExtensionManifest | null {
  if (!isObject(raw) || !Array.isArray(raw.plugins)) return null;
  const extensions: MistyExtension[] = [];
  for (const plugin of raw.plugins) {
    if (!isObject(plugin)) continue;
    const name = asString(plugin.name);
    if (!name) continue;
    const version = asString(plugin.version) ?? "0.0.0";
    const description = asString(plugin.description) ?? "";
    const publisher = isObject(plugin.author)
      ? asString(plugin.author.name)
      : asString(plugin.author);
    const sourcePath = asString(plugin.source);

    if (Array.isArray(plugin.skills)) {
      for (const skillPath of plugin.skills) {
        const path = asString(skillPath);
        if (!path) continue;
        extensions.push({
          id: slugifyId(`${name}-${path.split("/").filter(Boolean).pop() ?? "skill"}`),
          kind: "skill",
          name,
          description,
          version,
          publisher,
          path,
          sourceFormat: "claude-marketplace",
          sourcePath,
        });
      }
    } else if (sourcePath) {
      extensions.push({
        id: slugifyId(name),
        kind: "skill",
        name,
        description,
        version,
        publisher,
        path: sourcePath,
        sourceFormat: "claude-marketplace",
        sourcePath,
      });
    }

    if (isObject(plugin.mcpServers)) {
      for (const [serverName, cfg] of Object.entries(plugin.mcpServers)) {
        const transport = parseMcpTransport(cfg);
        if (!transport) continue;
        extensions.push({
          id: slugifyId(`${name}-mcp-${serverName}`),
          kind: "mcp",
          name: serverName,
          description,
          version,
          publisher,
          transport,
          sourceFormat: "claude-marketplace",
          sourcePath,
        });
      }
    }
  }
  return emptyManifest(repoUrl, "claude-marketplace", extensions, {
    name: asString(raw.name),
    description: asString(raw.description),
  });
}

/** 3. Single Claude plugin manifest (`.claude-plugin/plugin.json`). */
export function parseClaudePlugin(raw: unknown, repoUrl: string): MistyExtensionManifest | null {
  if (!isObject(raw)) return null;
  const name = asString(raw.name);
  if (!name) return null;
  const hasPluginShape =
    raw.skills !== undefined || raw.mcpServers !== undefined || raw.commands !== undefined;
  if (!hasPluginShape) return null;

  const synthetic = {
    name,
    description: raw.description,
    plugins: [raw],
  };
  const parsed = parseClaudeMarketplace(synthetic, repoUrl);
  if (!parsed) return null;
  return {
    ...parsed,
    detectedFormat: "claude-plugin",
    extensions: parsed.extensions.map((ext) => ({ ...ext, sourceFormat: "claude-plugin" })),
  };
}

/** 4. Standard `.mcp.json` / `mcp.json` (`{ mcpServers: ... }` or `{ servers: ... }`). */
export function parseMcpJson(raw: unknown, repoUrl: string): MistyExtensionManifest | null {
  if (!isObject(raw)) return null;
  const map = isObject(raw.mcpServers)
    ? raw.mcpServers
    : isObject(raw.servers)
      ? raw.servers
      : null;
  if (!map) return null;
  const extensions: MistyExtension[] = [];
  for (const [name, cfg] of Object.entries(map)) {
    const transport = parseMcpTransport(cfg);
    if (!transport) continue;
    extensions.push({
      id: slugifyId(`mcp-${name}`),
      kind: "mcp",
      name,
      description: isObject(cfg) ? (asString(cfg.description) ?? "") : "",
      version: isObject(cfg) ? (asString(cfg.version) ?? "0.0.0") : "0.0.0",
      transport,
      sourceFormat: "mcp-json",
    });
  }
  return emptyManifest(repoUrl, "mcp-json", extensions);
}

/** 5. Official MCP Registry `server.json` format. */
export function parseMcpRegistryServer(
  raw: unknown,
  repoUrl: string,
): MistyExtensionManifest | null {
  if (!isObject(raw)) return null;
  const name = asString(raw.name);
  const remotes = Array.isArray(raw.remotes) ? raw.remotes : [];
  const packages = Array.isArray(raw.packages) ? raw.packages : [];
  if (!name || (remotes.length === 0 && packages.length === 0)) return null;

  const extensions: MistyExtension[] = [];
  const description = asString(raw.description) ?? "";
  const version = asString(raw.version) ?? "0.0.0";

  for (const remote of remotes) {
    if (!isObject(remote)) continue;
    const url = asString(remote.url);
    if (!url) continue;
    const rawType = asString(remote.type)?.toLowerCase() ?? "";
    const type = rawType.includes("sse") ? "sse" : "http";
    extensions.push({
      id: slugifyId(`mcp-${name}`),
      kind: "mcp",
      name,
      description,
      version,
      transport: { type, url },
      sourceFormat: "mcp-registry-server",
    });
    break; // Prefer first remote endpoint for the canonical entry.
  }

  if (extensions.length === 0) {
    const pkg = packages.find(isObject);
    if (pkg) {
      const registryType = asString(pkg.registryType) ?? asString(pkg.registry_type);
      const identifier = asString(pkg.identifier);
      if (identifier) {
        const command = registryType === "pypi" ? "uvx" : "npx";
        const args = registryType === "pypi" ? [identifier] : ["-y", identifier];
        extensions.push({
          id: slugifyId(`mcp-${name}`),
          kind: "mcp",
          name,
          description,
          version,
          transport: { type: "stdio", command, args },
          sourceFormat: "mcp-registry-server",
        });
      }
    }
  }

  return emptyManifest(repoUrl, "mcp-registry-server", extensions, { name, description });
}

function stripQuotes(value: string): string {
  const trimmed = value.trim();
  if (
    trimmed.length >= 2 &&
    ((trimmed.startsWith('"') && trimmed.endsWith('"')) ||
      (trimmed.startsWith("'") && trimmed.endsWith("'")))
  ) {
    return trimmed.slice(1, -1);
  }
  return trimmed;
}

/** 6. Single `SKILL.md` file with optional YAML frontmatter. */
export function parseSkillMarkdown(
  markdown: string,
  path: string,
  repoUrl: string,
): MistyExtensionManifest {
  let name = path.split("/").filter(Boolean).slice(-2, -1)[0] || "skill";
  let description = "";

  const match = /^---\r?\n([\s\S]*?)\r?\n---/.exec(markdown);
  if (match) {
    for (const line of match[1].split(/\r?\n/)) {
      const idx = line.indexOf(":");
      if (idx === -1) continue;
      const key = line.slice(0, idx).trim().toLowerCase();
      const val = stripQuotes(line.slice(idx + 1));
      if (key === "name" && val) name = val;
      if (key === "description" && val) description = val;
    }
  }

  return emptyManifest(repoUrl, "skill-markdown", [
    {
      id: slugifyId(`skill-${name}`),
      kind: "skill",
      name,
      description,
      version: "0.0.0",
      path,
      sourceFormat: "skill-markdown",
      sourcePath: path,
    },
  ]);
}

/**
 * Auto-detects any supported GitHub extension format and normalizes it into
 * Misty's single universal `MistyExtensionManifest`.
 */
export function parseGitHubExtensionSource(input: {
  repoUrl: string;
  filePath: string;
  content: string;
}): MistyExtensionManifest {
  const lowerPath = input.filePath.toLowerCase();
  if (lowerPath.endsWith("skill.md")) {
    return parseSkillMarkdown(input.content, input.filePath, input.repoUrl);
  }

  let parsed: unknown;
  try {
    parsed = JSON.parse(input.content);
  } catch {
    return emptyManifest(input.repoUrl, "unknown", []);
  }

  return (
    parseMistyManifest(parsed, input.repoUrl) ??
    parseClaudeMarketplace(parsed, input.repoUrl) ??
    parseClaudePlugin(parsed, input.repoUrl) ??
    parseMcpRegistryServer(parsed, input.repoUrl) ??
    parseMcpJson(parsed, input.repoUrl) ??
    emptyManifest(input.repoUrl, "unknown", [])
  );
}
