import { createDeviceSetting } from "@/shared/lib/device_setting";

export const useSavedInputDevice = createDeviceSetting<string>({
  scope: "voice-input-device",
  defaults: "",
  normalize: (stored) => (typeof stored === "string" ? stored.trim() : ""),
  legacyKey: "misty.voice.input-device",
});
