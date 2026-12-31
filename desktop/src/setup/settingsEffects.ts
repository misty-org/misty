import { configureStartupPreference } from "@/shell";
import { configureLinkPreviews } from "@/features/file-access";
import { onSettingsApplied, settingsBoolean } from "@/features/settings";

function applyFeatureSettings(document: Record<string, unknown>): void {
  configureLinkPreviews(settingsBoolean(document, "general", "browser_link_previews", true));
  configureStartupPreference({
    reopenLastSession: settingsBoolean(document, "general", "reopen_last_session", true),
  });
}

onSettingsApplied(applyFeatureSettings);
