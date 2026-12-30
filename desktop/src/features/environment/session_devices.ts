import { createDeviceSettingMap } from "@/shared/lib/device_setting_map";

/** The computer a person picked for one chat, or for a chat they haven't started yet. */
export const sessionDevices = createDeviceSettingMap<string>({
  scope: "misty.session-devices",
  normalize: (saved) => (typeof saved === "string" && saved.trim() ? saved.trim() : undefined),
});
