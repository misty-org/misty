import type { ThemeFiles } from "./themes";

export const SKILL_MD_MAX_BYTES = 256 * 1024;
export const SKILL_LIMIT = 32;

export type PluginSkillContribution = {
  id?: string;
  path: string;
};

export type PluginSkillEntry = {
  id: string;
  name: string;
  description: string;
  path: string;
  body: string;
};

function parseFrontmatter(text: string): { name?: string; description?: string; body: string } {
  const match = /^---\r?\n([\s\S]*?)\r?\n---\r?\n?([\s\S]*)$/.exec(text);
  if (!match) return { body: text.trim() };
  const [, header, body] = match;
  let name: string | undefined;
  let description: string | undefined;
  for (const line of header.split(/\r?\n/)) {
    const kv = /^([A-Za-z0-9_-]+)\s*:\s*(.*)$/.exec(line.trim());
    if (!kv) continue;
    const value = kv[2].trim().replace(/^["']|["']$/g, "");
    if (kv[1] === "name" && value) name = value;
    if (kv[1] === "description" && value) description = value;
  }
  return { name, description, body: body.trim() };
}

function fallbackSkillId(path: string, index: number): string {
  const segments = path.split("/").filter(Boolean);
  const candidate = segments.length >= 2 ? segments[segments.length - 2] : segments[0];
  const cleaned = candidate?.replace(/\.md$/i, "").trim();
  return cleaned || `skill-${index + 1}`;
}

export function readPluginSkills(
  contributions: readonly PluginSkillContribution[],
  files: ThemeFiles,
  assets: ThemeFiles,
): { skills: PluginSkillEntry[]; issues: string[] } {
  const skills: PluginSkillEntry[] = [];
  const issues: string[] = [];

  if (contributions.length > SKILL_LIMIT) {
    issues.push(`A plugin can contribute at most ${SKILL_LIMIT} skills.`);
    return { skills, issues };
  }

  for (const [index, entry] of contributions.entries()) {
    const raw = Object.hasOwn(files, entry.path) ? files[entry.path] : undefined;
    if (typeof raw !== "string") {
      issues.push(`Skill ${entry.path} is missing. Import the plugin folder.`);
      continue;
    }
    if (raw.includes("\0") || new TextEncoder().encode(raw).length > SKILL_MD_MAX_BYTES) {
      issues.push(`Skill ${entry.path} must be UTF-8 text up to 256 KB.`);
      continue;
    }
    const parsed = parseFrontmatter(raw);
    const id = entry.id?.trim() || fallbackSkillId(entry.path, index);
    assets[entry.path] = raw;
    skills.push({
      id,
      name: parsed.name ?? id,
      description: parsed.description ?? "",
      path: entry.path,
      body: parsed.body,
    });
  }

  return { skills, issues };
}
