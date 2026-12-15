import { createDeviceSetting } from "@/shared/lib/device_setting";

const defaults = {
  agentFinished: true,
  agentNeedsInput: true,
  join: true,
  leave: true,
  personJoined: true,
  personLeft: true,
  mute: true,
  unmute: true,
};

export const useSoundPreferences = createDeviceSetting({
  scope: "sound-preferences",
  defaults,
  normalize(stored) {
    const value = { ...defaults };
    if (stored && typeof stored === "object") {
      for (const id of Object.keys(defaults) as (keyof typeof defaults)[]) {
        value[id] = (stored as Partial<typeof defaults>)[id] !== false;
      }
    }
    return value;
  },
});
