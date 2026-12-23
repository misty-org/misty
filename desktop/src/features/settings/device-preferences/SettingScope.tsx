import { createContext, useContext } from "react";
import { resolveSetting } from "./setting_resolution";
import { settingDefinitions } from "./registry";
import type { SettingOwnership } from "./registry";
import { useDevicePreferences } from "./store";
export const SettingsPageScope = createContext<{ page: string; owner: SettingOwnership } | null>(
  null,
);
export function useSettingReset(label: string): (() => void) | null {
  const page = useContext(SettingsPageScope);
  const store = useDevicePreferences();
  const definition = settingDefinitions.find(
    (d) => d.label === label && page !== null && d.page === page.page,
  );
  if (!definition || !store.ready || !store.state) return null;
  if (resolveSetting(store.state, definition.id).value === definition.default) return null;
  return () => void store.edit(definition.id, undefined, { stage: true }).catch(() => {});
}
