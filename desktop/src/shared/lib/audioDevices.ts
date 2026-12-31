import { createDeviceSetting } from "@/shared/lib/deviceSetting";

const normalize = (stored: unknown) => (typeof stored === "string" ? stored.trim() : "");

export const useSavedInputDevice = createDeviceSetting<string>({
  scope: "voice-input-device",
  defaults: "",
  normalize,
});

export const useSavedSpeaker = createDeviceSetting<string>({
  scope: "call-audio-output-device",
  defaults: "",
  normalize,
});
