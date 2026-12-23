import { createDeviceSetting } from "@/shared/lib/device_setting";
import { desktopOs } from "@/shared/platform/desktop_os";

export const useTrayHidden = createDeviceSetting<boolean>({
  scope: "tray-hidden",
  defaults: false,
  normalize: (stored) => stored === true,
});

export const trayIconLabel = (): string =>
  desktopOs() === "macos" ? "Show the menu bar icon" : "Show the system tray icon";
