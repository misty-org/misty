import { registerSettingsSections, type SettingsSection } from "@/features/settings";

export const settingsSectionIds = [
  "account",
  "status",
  "account-removal",
  "sessions",
  "two-factor",
  "password",
  "blocked",
  "website-data",
  "general",
  "updates",
  "server",
  "network",
  "diagnostics",
  "notifications",
  "appearance",
  "display",
  "editor",
  "voice-audio",
  "voice-video",
  "shortcuts",
  "models",
  "engines-clis",
  "engines-channels",
  "agents-behavior",
  "agents-permissions",
  "agents-approvals",
  "agents-folders",
  "agents-lending",
  "agents-versions",
  "agents-sandbox",
  "connected-apps",
  "mcp-servers",
] as const satisfies readonly SettingsSection[];

registerSettingsSections(settingsSectionIds, async () => {
  const { settingsSections } = await import("./SettingsSectionList");
  return settingsSections;
});
