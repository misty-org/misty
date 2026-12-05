import { booleanSetting } from "@/features/settings/SettingsControls";

export function selectSearchSources(document?: Record<string, unknown> | null) {
  const source = document ?? {};
  const files = booleanSetting(source, "search", "project_files", true);
  const apps = booleanSetting(source, "search", "apps", true);
  return { files, apps, key: `${+files}${+apps}` } as const;
}
