import { create } from "zustand";
import { isHubSection, openHubSection, type HubSection } from "@/shared/lib/hub_route";
import type { SettingsSection } from "./settings_types";

export const openSettingsEvent = "misty:open-settings";

export interface OpenSettingsDetail {
  section?: SettingsSection;
  focus?: string;
}

/** Opens Settings at a section. One that moved to the Hub opens there. */
export function openSettings(section?: SettingsSection | HubSection, focus?: string) {
  if (section && isHubSection(section)) {
    if (useSettingsOpen.getState().open) window.dispatchEvent(new Event("misty:close-settings"));
    openHubSection(section);
    return;
  }
  window.dispatchEvent(
    new CustomEvent<OpenSettingsDetail>(openSettingsEvent, { detail: { section, focus } }),
  );
}

export const useSettingsOpen = create<{ open: boolean }>(() => ({ open: false }));
