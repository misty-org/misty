import { hasTauriInternals } from "@/shared/platform/tauri";

export const desktopSnapShotsAvailable = () =>
  hasTauriInternals() && navigator.platform.includes("Mac");
