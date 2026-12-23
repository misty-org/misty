import { appZoomFromStoredScale, appZoomStoredDefault } from "@/shared/hooks/use_app_zoom";
import { booleanSetting, numberSetting, stringSetting } from "@/features/settings/settings_values";
import type { AppThemeMode } from "./app_theme";
export const settingsBoolean = booleanSetting;
export const settingsNumber = numberSetting;
export const settingsString = stringSetting;
export function selectAppearancePreferences(
  document: Record<string, unknown> | null | undefined,
): AppearancePreferences {
  const source = document ?? {};
  return {
    appZoom: appZoomFromStoredScale(
      settingsNumber(source, "appearance", "app_zoom", appZoomStoredDefault),
    ),
    reduceMotion: settingsBoolean(source, "appearance", "reduce_motion", false),
    themeMode: themeMode(settingsString(source, "appearance", "theme_mode", "dark")),
  };
}
function themeMode(value: string): AppThemeMode {
  return value === "system" || value === "light" ? value : "dark";
}
interface AppearancePreferences {
  appZoom: number;
  reduceMotion: boolean;
  themeMode: AppThemeMode;
}
