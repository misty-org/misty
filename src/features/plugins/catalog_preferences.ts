import { createDeviceSettingMap } from "@/shared/lib/device_setting_map";

export interface PluginCatalogPreferences {
  includeOfficialExecutables: boolean;
  includeCommunity: boolean;
}

const DEFAULT_PREFS: PluginCatalogPreferences = {
  includeOfficialExecutables: false,
  includeCommunity: false,
};

const prefsMap = createDeviceSettingMap<PluginCatalogPreferences>({
  scope: "plugins.catalog.sources.v1",
  normalize(raw) {
    if (!raw || typeof raw !== "object" || Array.isArray(raw)) return DEFAULT_PREFS;
    const obj = raw as Record<string, unknown>;
    return {
      includeOfficialExecutables: obj.includeOfficialExecutables === true,
      includeCommunity: obj.includeCommunity === true,
    };
  },
});

export function getCatalogPreferences(scope: string): PluginCatalogPreferences {
  return prefsMap.get(scope) ?? DEFAULT_PREFS;
}

export function setCatalogPreferences(
  scope: string,
  patch: Partial<PluginCatalogPreferences>,
): PluginCatalogPreferences {
  const next = { ...getCatalogPreferences(scope), ...patch };
  prefsMap.set(scope, next);
  return next;
}

export function useCatalogPreferences(scope: string): PluginCatalogPreferences {
  return prefsMap.useEntry(scope) ?? DEFAULT_PREFS;
}
