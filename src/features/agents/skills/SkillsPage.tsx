// Adapted from Orca components/skills/SkillsPage.tsx, 298e0587. MIT © 2026 Lovecast Inc.

import { type DiscoveredSkill } from "@misty/ui";
import { ENGINE_NAMES, type EngineId } from "@/features/engine-config/channels";
import { type SharedSkillEntry } from "@/features/agents/tools/skills_and_project_api";

export function catalogRows(results: { engine: EngineId; skills: SharedSkillEntry[] }[]) {
  const catalog = new Map<string, DiscoveredSkill>();
  for (const { engine, skills } of results)
    for (const skill of skills) {
      if (!skill.insert?.trim()) continue;
      const sourceKind =
        skill.scope === "project"
          ? "repo"
          : skill.scope === "user"
            ? "home"
            : skill.scope === "plugin"
              ? "plugin"
              : "bundled";
      const id = JSON.stringify([sourceKind, skill.path || engine, skill.name]);
      const row: DiscoveredSkill = catalog.get(id) ?? {
        id,
        sourceKind,
        skillFilePath: skill.path,
        updatedAt: skill.updatedAt,
        name: skill.name,
        description: skill.description,
        providers: [],
      };
      row.providers.push({ id: engine, label: ENGINE_NAMES[engine], insert: skill.insert.trim() });
      catalog.set(id, row);
    }
  return [...catalog.values()].sort((left, right) => left.name.localeCompare(right.name));
}
