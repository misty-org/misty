import { playSnapShotSound } from "./snap_shot_sound";
import { hasTauriInternals } from "@/shared/platform/tauri";
import { isMobileApp } from "@/shared/platform/mobile";
import { useDevicePreferences } from "./device-preferences/store";

export const desktopSnapShotsAvailable = () =>
  hasTauriInternals() && !isMobileApp() && navigator.platform.includes("Mac");

function enabled(state: ReturnType<typeof useDevicePreferences.getState>) {
  return (
    desktopSnapShotsAvailable() &&
    state.ready &&
    !state.dirty &&
    !state.error &&
    state.state?.values["app.snap-shot.enabled"] === true
  );
}
export const useSnapShotsEnabled = () => useDevicePreferences(enabled);
export const snapShotsEnabled = () => enabled(useDevicePreferences.getState());

export function playCaptureCue() {
  const state = useDevicePreferences.getState();
  if (!enabled(state)) return;
  const sound = state.state?.values["app.snap-shot.sound"] ?? "soft-pop";
  if (sound === "soft-pop" || sound === "camera-shutter") playSnapShotSound(sound);
}

export const useSnapShotModifier = () =>
  useDevicePreferences((state) => {
    if (!enabled(state)) return "off";
    const key = state.state?.values["app.snap-shot.modifier"] ?? "shift";
    return key === "shift" || key === "command" || key === "control" || key === "option"
      ? key
      : "off";
  });
