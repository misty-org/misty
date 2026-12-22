import { hasTauriInternals } from "@/shared/platform/tauri";
import { isMobileApp } from "@/shared/platform/mobile";

export const desktopSnapShotsAvailable = () =>
  hasTauriInternals() && !isMobileApp() && navigator.platform.includes("Mac");
