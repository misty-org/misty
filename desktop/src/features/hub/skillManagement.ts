import { invoke } from "@api/native/invoke";
import { skillsAndProjectAPI } from "@features/agents/skillLibrary";

/** Sentinel stored in `ExtensionBinding.bots` meaning a skill applies to all Bots. */
export const BOT_SCOPE_ALL = "*";

export type BotSkillScope = "off" | "all" | "specific";

export interface ManagedSkillRecord {
  skillId: string;
  slug: string;
  name: string;
  description: string;
  content: string;
  sourceKind: "authored" | "local" | "npx" | "repo" | string;
  sourceRef: string;
  filePath: string;
  sha256: string;
  locallyEdited: boolean;
  updatedAt: number;
}

export interface DiscoveredSkillCandidate {
  slug: string;
  name: string;
  description: string;
  relativePath: string;
  sha256: string;
  blocked: boolean;
  findings: string[];
  alreadyExists: boolean;
}

export interface ImportSkillsResult {
  source: string;
  sourceKind: string;
  candidates: DiscoveredSkillCandidate[];
  imported: ManagedSkillRecord[];
}

export interface UpdateSkillResult {
  status: "updated" | "up_to_date" | "confirm_overwrite" | string;
  skill?: ManagedSkillRecord | null;
  message?: string | null;
}

export interface SkillContentView {
  content: string;
  editable: boolean;
  sourceKind: string;
  sourceRef: string;
  locallyEdited: boolean;
  filePath: string;
}

export interface ProjectSkillItem {
  id: string;
  name: string;
  description: string;
  path: string;
  folderName: string;
}

export function botSkillScope(bots: readonly string[]): BotSkillScope {
  if (bots.includes(BOT_SCOPE_ALL)) return "all";
  if (bots.length > 0) return "specific";
  return "off";
}

export function isSkillAssignedToBot(bots: readonly string[], botId: string): boolean {
  return bots.includes(BOT_SCOPE_ALL) || bots.includes(botId);
}

export function toggleBotInSkillScope(
  currentBots: readonly string[],
  botId: string,
  enabled: boolean,
  allBotIds: readonly string[],
): string[] {
  if (currentBots.includes(BOT_SCOPE_ALL)) {
    if (enabled) return [BOT_SCOPE_ALL];
    return allBotIds.filter((id) => id !== botId);
  }
  const withoutAll = currentBots.filter((id) => id !== BOT_SCOPE_ALL);
  if (enabled) return [...new Set([...withoutAll, botId])];
  return withoutAll.filter((id) => id !== botId);
}

/** Extracts frontmatter `name`, `description`, and Markdown `instructions` body from a SKILL.md. */
export function splitSkillMarkdown(
  markdown: string,
  fallbackName = "",
  fallbackDescription = "",
): { name: string; description: string; instructions: string } {
  let name = fallbackName;
  let description = fallbackDescription;
  const match = /^---\r?\n([\s\S]*?)\r?\n---\r?\n?([\s\S]*)$/.exec(markdown);
  if (!match) {
    return { name, description, instructions: markdown.trim() };
  }
  for (const line of match[1]!.split(/\r?\n/)) {
    const colon = line.indexOf(":");
    if (colon === -1) continue;
    const key = line.slice(0, colon).trim().toLowerCase();
    let val = line.slice(colon + 1).trim();
    if (
      val.length >= 2 &&
      ((val.startsWith('"') && val.endsWith('"')) || (val.startsWith("'") && val.endsWith("'")))
    ) {
      val = val.slice(1, -1);
    }
    if (key === "name" && val) name = val;
    if (key === "description" && val) description = val;
  }
  return { name, description, instructions: (match[2] ?? "").trim() };
}

export function importLocalSkills(params: {
  folderPath: string;
  selectedSlugs?: string[];
  previewOnly?: boolean;
}): Promise<ImportSkillsResult> {
  return invoke<ImportSkillsResult>("skills_import_local", {
    folderPath: params.folderPath,
    selectedSlugs: params.selectedSlugs ?? null,
    previewOnly: params.previewOnly ?? false,
  });
}

export function importNpxSkills(params: {
  source: string;
  selectedSlugs?: string[];
  previewOnly?: boolean;
}): Promise<ImportSkillsResult> {
  return invoke<ImportSkillsResult>("skills_import_npx", {
    source: params.source,
    selectedSlugs: params.selectedSlugs ?? null,
    previewOnly: params.previewOnly ?? false,
  });
}

export function saveCustomSkill(params: {
  skillId?: string;
  name: string;
  description: string;
  instructions: string;
  overwrite?: boolean;
  fromAgent?: boolean;
}): Promise<ManagedSkillRecord> {
  return invoke<ManagedSkillRecord>("skills_save_custom", {
    skillId: params.skillId ?? null,
    name: params.name,
    description: params.description,
    instructions: params.instructions,
    overwrite: params.overwrite ?? false,
    fromAgent: params.fromAgent ?? false,
  });
}

export function deleteManagedSkill(skillId: string): Promise<void> {
  return invoke<void>("skills_delete_managed", { skillId });
}

export function updateSkillFromSource(skillId: string, force = false): Promise<UpdateSkillResult> {
  return invoke<UpdateSkillResult>("skills_update_from_source", { skillId, force });
}

export function readSkillContent(extensionId: string): Promise<SkillContentView> {
  return invoke<SkillContentView>("skills_read_content", { extensionId });
}

/** Discovers project-level skills (`.agents/skills`, `.claude/skills`) across linked folders. */
export async function readProjectSkills(account: string): Promise<ProjectSkillItem[]> {
  if (!account) return [];
  const folders = await invoke<string[]>("space_folders_linked", { account }).catch(
    () => [] as string[],
  );
  if (!folders.length) return [];
  const results = await Promise.allSettled(
    folders.map(async (folder) => {
      const entries = await skillsAndProjectAPI.discoverSkills(folder);
      const folderName = folder.replace(/\\/g, "/").split("/").filter(Boolean).at(-1) ?? folder;
      return entries
        .filter((entry) => entry.scope === "project" && entry.path)
        .map<ProjectSkillItem>((entry) => ({
          id: `project-skill:${entry.path}`,
          name: entry.name,
          description: entry.description,
          path: entry.path,
          folderName,
        }));
    }),
  );
  const seen = new Set<string>();
  const out: ProjectSkillItem[] = [];
  for (const result of results) {
    if (result.status !== "fulfilled") continue;
    for (const item of result.value) {
      if (seen.has(item.path)) continue;
      seen.add(item.path);
      out.push(item);
    }
  }
  return out.sort((a, b) => a.name.localeCompare(b.name));
}

export function managedSourceLabel(kind: string, sourceRef: string): string {
  switch (kind) {
    case "authored":
      return "Custom skill";
    case "local": {
      const folder = sourceRef.replace(/\\/g, "/").split("/").filter(Boolean).at(-1);
      return folder ? `Local folder, ${folder}` : "Local folder";
    }
    case "npx":
      return "npx skills";
    case "repo":
      return "GitHub repo (edited)";
    default:
      return "Misty skill";
  }
}

export function skillSlugOf(name: string): string {
  return (
    name
      .trim()
      .toLowerCase()
      .replace(/[^a-z0-9]+/g, "-")
      .replace(/^-+|-+$/g, "")
      .slice(0, 64) || "skill"
  );
}
