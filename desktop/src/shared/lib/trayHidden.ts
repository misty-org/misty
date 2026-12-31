import { createDeviceSetting } from "@/shared/lib/deviceSetting";
import { desktopOs } from "@/shared/platform/desktopOs";

export const useTrayHidden = createDeviceSetting<boolean>({
  scope: "tray-hidden",
  defaults: false,
  normalize: (stored) => stored === true,
});

export const trayIconLabel = (): string =>
  desktopOs() === "macos" ? "Show the menu bar icon" : "Show the system tray icon";
