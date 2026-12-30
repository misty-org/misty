import { create } from "zustand";
import {
  isDeviceSection,
  openDevicesDialog,
  type DeviceSection,
} from "@/shared/lib/devices_dialog";
import { isHubSection, openHubSection, type HubSection } from "@/shared/lib/hub_route";
import { openServerDialog } from "@/shared/lib/server_dialog";
import type { SettingsSection } from "./settings_types";

export const openSettingsEvent = "misty:open-settings";

export interface OpenSettingsDetail {
  section?: SettingsSection;
  focus?: string;
}

/** Opens Settings at a section. Hub, Devices, and Server sections open in their own views. */
export function openSettings(
  section?: SettingsSection | HubSection | DeviceSection | "server",
  focus?: string,
) {
  if (section === "server") {
    if (useSettingsOpen.getState().open) window.dispatchEvent(new Event("misty:close-settings"));
    openServerDialog();
    return;
  }
  if (section && isDeviceSection(section)) {
    if (useSettingsOpen.getState().open) window.dispatchEvent(new Event("misty:close-settings"));
    openDevicesDialog(section);
    return;
  }
  if (section && isHubSection(section)) {
    if (useSettingsOpen.getState().open) window.dispatchEvent(new Event("misty:close-settings"));
    openHubSection(section, focus);
    return;
  }
  window.dispatchEvent(
    new CustomEvent<OpenSettingsDetail>(openSettingsEvent, { detail: { section, focus } }),
  );
}

export const useSettingsOpen = create<{ open: boolean }>(() => ({ open: false }));
