import { normalizeHistoryOptions, type HistoryOptions } from "@/features/engine-config/usage";
import { createDeviceSettingMap } from "@/shared/lib/device_setting_map";

/** How the usage dashboard is set in each Space's window. */
export const usagePreferences = createDeviceSettingMap<HistoryOptions>({
  scope: "shell.run-usage.v1",
  normalize: normalizeHistoryOptions,
});
export const usageOwner = (account: string, profile: string, spaceId: string | null) =>
  JSON.stringify([account, profile, spaceId]);
