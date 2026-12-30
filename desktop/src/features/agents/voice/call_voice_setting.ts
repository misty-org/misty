import { createDeviceSetting } from "@/shared/lib/device_setting";

/** The voice agents speak with in a call. Empty is the computer's own choice. */
export const useSavedCallVoice = createDeviceSetting<string>({
  scope: "agent-call-voice",
  defaults: "",
  normalize: (stored) => (typeof stored === "string" ? stored.trim() : ""),
});

/** A voice this computer can speak with. */
export interface VoiceChoice {
  name: string;
  language: string;
}
