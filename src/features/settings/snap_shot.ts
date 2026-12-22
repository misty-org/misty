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
