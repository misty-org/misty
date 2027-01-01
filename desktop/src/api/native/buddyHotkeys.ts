import { invoke } from "@api/native/invoke";

export interface BuddyHotkeyConfig {
  buddyShortcut: string;
  dictationShortcut: string;
  showAppShortcut?: string;
  callPttShortcut?: string;
  enabled: boolean;
}

export const buddyHotkeysAPI = {
  hotkeysGet: () => invoke<BuddyHotkeyConfig>("buddy_hotkeys_get"),
  hotkeysSet: (config: BuddyHotkeyConfig) =>
    invoke<BuddyHotkeyConfig>("buddy_hotkeys_set", { config }),
};
