import { createDeviceSetting } from "@/shared/lib/deviceSetting";

export const useDoNotDisturb = createDeviceSetting<boolean>({
  scope: "do-not-disturb",
  defaults: false,
  normalize: (stored) => stored === true,
});
