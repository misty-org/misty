import { invoke } from "@api/native/invoke";
import { hasTauriInternals } from "@shared/platform/tauri";
import { errorText } from "@shared/lib/format";
import { mcpAPI } from "@features/agents/engine-config/mcp";
import type { McpKeyValueInput, McpManagedServer } from "@features/agents/engine-config/mcp";
import type { SpaceTeamMcpServer, SpaceTeamSkill } from "@features/spaces/team-environment";
import { loadExtensionHubState } from "./githubRepos";
import { scanExtensionFiles, type SecurityFinding } from "./security";

const DEFAULT_TEAM_MCP_ENGINES = ["claude", "codex"];

export interface ManagedTeamSkillSummary {
  skillId: string;
  slug: string;
  filePath: string;
}

export interface TeamSkillApplyResult {
  skill: SpaceTeamSkill;
  localSlug: string;
  localSkillId: string;
  filePath?: string;
  warnings: SecurityFinding[];
}

export interface TeamMcpStageResult {
  server: SpaceTeamMcpServer;
  staged: McpManagedServer | null;
  needsLocalKeys: string[];
  needsLocalHeaders: string[];
}

export interface TeamExtensionSyncReport {
  skillsApplied: TeamSkillApplyResult[];
  skillsSkipped: Array<{ name: string; reason: string }>;
  mcpsStaged: TeamMcpStageResult[];
  mcpsSkipped: Array<{ name: string; reason: string }>;
}

/**
 * Produces a deterministic, collision-safe local slug for a Space team skill inside
 * `~/.misty/shared/skills/` (max 64 chars, lowercase `[a-z0-9_-]`).
 */
export function teamSkillLocalSlug(spaceId: string, skillSlug: string): string {
  const spaceTag = spaceId
    .toLowerCase()
    .replace(/[^a-z0-9]+/g, "")
    .slice(0, 8);
  const cleanSlug = skillSlug
    .toLowerCase()
    .replace(/[^a-z0-9_-]+/g, "-")
    .replace(/^-+|-+$/g, "");
  const combined = `team-${spaceTag || "space"}-${cleanSlug || "skill"}`;
  return combined.slice(0, 64).replace(/-+$/g, "");
}

export function teamSkillLocalId(spaceId: string, skillSlug: string): string {
  return `managed-skill:${teamSkillLocalSlug(spaceId, skillSlug)}`;
}

/**
 * Splits optional YAML frontmatter (`name`, `description`, `version`) from a Markdown skill file.
 */
export function parseTeamSkillMarkdown(
  markdown: string,
  fallbackName = "",
  fallbackDescription = "",
  fallbackVersion = "1.0.0",
): { name: string; description: string; version: string; instructions: string } {
  let name = fallbackName;
  let description = fallbackDescription;
  let version = fallbackVersion;
  const match = /^---\r?\n([\s\S]*?)\r?\n---\r?\n?([\s\S]*)$/.exec(markdown.trim());
  if (!match) {
    return { name, description, version, instructions: markdown.trim() };
  }
  for (const line of match[1]!.split(/\r?\n/)) {
    const colon = line.indexOf(":");
    if (colon === -1) continue;
    const key = line.slice(0, colon).trim().toLowerCase();
    let value = line.slice(colon + 1).trim();
    if (
      value.length >= 2 &&
      ((value.startsWith('"') && value.endsWith('"')) ||
        (value.startsWith("'") && value.endsWith("'")))
    ) {
      value = value.slice(1, -1);
    }
    if (key === "name" && value) name = value;
    if (key === "description" && value) description = value;
    if (key === "version" && value) version = value;
  }
  return { name, description, version, instructions: (match[2] ?? "").trim() };
}

/**
 * Scans a Team skill's Markdown and companion files locally before writing to disk.
 */
export function scanTeamSkillContent(
  skill: Pick<SpaceTeamSkill, "slug" | "content_markdown" | "files">,
): {
  blocked: boolean;
  findings: SecurityFinding[];
} {
  const inputs = [
    { path: `${skill.slug || "skill"}/SKILL.md`, content: skill.content_markdown },
    ...(skill.files ?? []).map((f) => ({ path: f.path, content: f.content })),
  ];
  const findings = scanExtensionFiles(inputs);
  const blocked = findings.some((f) => f.severity === "critical");
  return { blocked, findings };
}

/**
 * Applies a single enabled Team skill into the local Misty managed skills store (`skills_save_custom`),
 * writing `~/.misty/shared/skills/<team-slug>/SKILL.md` and making it available to local agents.
 */
export async function applyTeamSkillToComputer(
  spaceId: string,
  skill: SpaceTeamSkill,
): Promise<TeamSkillApplyResult> {
  if (!hasTauriInternals()) {
    throw new Error("Applying Team skills is available in the Misty desktop app.");
  }
  const scan = scanTeamSkillContent(skill);
  if (scan.blocked) {
    const reason = scan.findings
      .filter((f) => f.severity === "critical")
      .map((f) => f.message)
      .join(" ");
    throw new Error(`Security check blocked "${skill.name}": ${reason}`);
  }
  const parsed = parseTeamSkillMarkdown(
    skill.content_markdown,
    skill.name,
    skill.description,
    skill.version,
  );
  const localSlug = teamSkillLocalSlug(spaceId, skill.slug);
  const localSkillId = teamSkillLocalId(spaceId, skill.slug);
  const saved = await invoke<{ skillId: string; slug: string; filePath: string }>(
    "skills_save_custom",
    {
      skillId: localSkillId,
      name: localSlug,
      description: parsed.description || skill.description || `Team skill: ${skill.name}`,
      instructions: parsed.instructions || skill.content_markdown,
      files: skill.files ?? [],
      overwrite: true,
    },
  );
  return {
    skill,
    localSlug: saved.slug || localSlug,
    localSkillId: saved.skillId || localSkillId,
    filePath: saved.filePath,
    warnings: scan.findings.filter((f) => f.severity === "warning"),
  };
}

/**
 * Removes a previously applied Team skill from this computer's local managed skills store.
 */
export async function removeTeamSkillFromComputer(
  spaceId: string,
  skillSlug: string,
): Promise<void> {
  if (!hasTauriInternals()) return;
  await invoke<void>("skills_delete_managed", {
    skillId: teamSkillLocalId(spaceId, skillSlug),
  });
}

/**
 * Returns the set of local skill IDs currently installed on this computer.
 */
export async function loadInstalledLocalSkillIds(): Promise<Set<string>> {
  if (!hasTauriInternals()) return new Set();
  try {
    const state = await loadExtensionHubState();
    return new Set(state.installedIds ?? []);
  } catch {
    return new Set();
  }
}

/**
 * Stages a Space's Team MCP server definition locally on this computer WITHOUT ever syncing secrets.
 * Existing locally sealed credentials/env values on this computer are preserved via `value: null`.
 */
export async function stageTeamMcpServerLocally(
  server: SpaceTeamMcpServer,
  localCredentials?: {
    envValues?: Record<string, string>;
    headerValues?: Record<string, string>;
    bearerToken?: string;
  },
): Promise<TeamMcpStageResult> {
  if (!hasTauriInternals()) {
    throw new Error("Staging Team MCP servers is available in the Misty desktop app.");
  }
  const managed = await mcpAPI
    .managedList()
    .catch(() => ({ servers: [], disabledToolsByServer: {} }));
  const existing = managed.servers.find(
    (item) => item.name.toLowerCase() === server.name.toLowerCase(),
  );

  const envInputs: McpKeyValueInput[] = server.env_keys.map((key) => {
    const provided = localCredentials?.envValues?.[key]?.trim();
    return { key, value: provided ? provided : null };
  });
  const headerInputs: McpKeyValueInput[] = server.headers_keys.map((key) => {
    const provided = localCredentials?.headerValues?.[key]?.trim();
    return { key, value: provided ? provided : null };
  });

  const bearer = localCredentials?.bearerToken?.trim();
  const authMode = bearer
    ? "bearer"
    : headerInputs.length > 0
      ? "headers"
      : (existing?.authMode ?? "none");

  const staged = await mcpAPI.save({
    entryId: existing?.entryId ?? null,
    name: server.name,
    transport: server.transport,
    url: server.transport === "stdio" ? null : server.url,
    command: server.transport === "stdio" ? server.command : null,
    args: server.transport === "stdio" ? server.args : [],
    env: envInputs,
    headers: headerInputs,
    authMode,
    bearerToken: bearer || null,
    keepExistingBearer: !bearer,
    engines: existing?.engines?.length ? existing.engines : DEFAULT_TEAM_MCP_ENGINES,
    enabled: server.enabled,
  });

  if (staged && server.disabled_tools.length > 0) {
    await mcpAPI
      .setToolEnabled({
        serverKey: staged.id,
        serverName: staged.name,
        toolNames: server.disabled_tools,
        enabled: false,
      })
      .catch(() => undefined);
  }

  const needsLocalKeys = server.env_keys.filter(
    (key) =>
      !localCredentials?.envValues?.[key]?.trim() && !(existing?.envKeys ?? []).includes(key),
  );
  const needsLocalHeaders = server.headers_keys.filter(
    (key) =>
      !localCredentials?.headerValues?.[key]?.trim() && !(existing?.headerKeys ?? []).includes(key),
  );

  return {
    server,
    staged,
    needsLocalKeys,
    needsLocalHeaders,
  };
}

/**
 * Syncs all enabled Team skills and Team MCP server definitions from a Space into this computer's
 * local Hub & runtime. Never transmits or stores credentials on the server.
 */
export async function syncSpaceTeamExtensionsToComputer(
  spaceId: string,
  skills: readonly SpaceTeamSkill[],
  mcpServers: readonly SpaceTeamMcpServer[],
): Promise<TeamExtensionSyncReport> {
  const report: TeamExtensionSyncReport = {
    skillsApplied: [],
    skillsSkipped: [],
    mcpsStaged: [],
    mcpsSkipped: [],
  };
  for (const skill of skills) {
    if (!skill.enabled) {
      report.skillsSkipped.push({ name: skill.name, reason: "Disabled in Space settings" });
      continue;
    }
    try {
      report.skillsApplied.push(await applyTeamSkillToComputer(spaceId, skill));
    } catch (reason) {
      report.skillsSkipped.push({ name: skill.name, reason: errorText(reason) });
    }
  }
  for (const server of mcpServers) {
    if (!server.enabled) {
      report.mcpsSkipped.push({ name: server.name, reason: "Disabled in Space settings" });
      continue;
    }
    try {
      report.mcpsStaged.push(await stageTeamMcpServerLocally(server));
    } catch (reason) {
      report.mcpsSkipped.push({ name: server.name, reason: errorText(reason) });
    }
  }
  return report;
}
