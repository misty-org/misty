import { skillsHubAPI, type SkillTargetId } from "@/features/engine-config/skills";
import { type PluginEntry } from "@/native/registry";
import type { ExploreCatalogApp, ExploreInstalledApps } from "./explore_apps";
import { installPlugin, installSkill, type useReadyEngines } from "./explore_installs";
import type { SkillUpdate } from "./explore_updates";

export const asksMore = (apps: ExploreInstalledApps, app: ExploreCatalogApp) =>
  app.permissions.some((permission) => !apps.approvedOf(app.id).includes(permission));

export const updateAppNow = (apps: ExploreInstalledApps, app: ExploreCatalogApp) =>
  apps.install(app.id, app.version, app.permissions);

export async function updateSkillNow(skill: SkillUpdate) {
  if (skill.entry) {
    await installSkill(skill.entry, skill.targets);
    return;
  }
  if (!skill.repoOwner || !skill.repoName) return;
  await skillsHubAPI.install(
    {
      key: skill.key,
      name: skill.name,
      description: skill.description,
      directory: skill.sourceDirectory || skill.directory,
      readmeUrl: skill.readmeUrl,
      repoOwner: skill.repoOwner,
      repoName: skill.repoName,
      repoBranch: skill.repoBranch ?? "main",
    },
    (skill.targets.length > 0 ? skill.targets : ["claude", "codex"]) as SkillTargetId[],
    false,
  );
}

export const updatePluginNow = (
  entry: PluginEntry,
  engines: ReturnType<typeof useReadyEngines>,
  ask: (engine: string, command: string) => Promise<boolean>,
) => installPlugin(entry, engines, ask);
