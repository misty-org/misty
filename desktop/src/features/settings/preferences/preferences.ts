import { appZoomFromStoredScale, appZoomStoredDefault } from "@/shared/hooks/useAppZoom";
import { booleanSetting, numberSetting, stringSetting } from "@/features/settings/settingsValues";
import type { AppThemeMode } from "./appTheme";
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
