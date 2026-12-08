import { registerSettingsSections, type SettingsSection } from "@/features/settings";

export const settingsSectionIds = [
  "account",
  "status",
  "computers",
  "two-factor",
  "blocked",
  "account-removal",
  "general",
  "updates",
  "server",
  "network",
  "diagnostics",
  "notifications",
  "appearance",
  "display",
  "shortcuts",
  "apps-data",
  "models",
  "engines-clis",
  "engines-channels",
  "agents-permissions",
  "agents-approvals",
  "agents-folders",
  "agents-lending",
  "agents-versions",
  "agents-sandbox",
  "agents-screens",
] as const satisfies readonly SettingsSection[];

registerSettingsSections(settingsSectionIds, async () => {
  const { settingsSections } = await import("./SettingsSectionList");
  return settingsSections;
});
