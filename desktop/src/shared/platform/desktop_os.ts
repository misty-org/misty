import { platform as osPlatform } from "@/shared/platform/os";
import { hasTauriInternals } from "./tauri";

type DesktopOs = "macos" | "windows" | "linux";

export function desktopOs(): DesktopOs {
  if (hasTauriInternals()) {
    try {
      const value = osPlatform();
      if (value === "macos" || value === "windows" || value === "linux") return value;
    } catch {}
  }
  const hint = typeof navigator === "undefined" ? "" : navigator.platform || navigator.userAgent;
  if (/mac/i.test(hint)) return "macos";
  return /linux/i.test(hint) ? "linux" : "windows";
}

export function microphoneSettingsHint(): string {
  const os = desktopOs();
  if (os === "windows")
    return "Allow it for Misty in Windows Settings › Privacy & security › Microphone, then try again.";
  if (os === "linux") return "Check that this computer's microphone is on, then try again.";
  return "Allow it for Misty in System Settings, then try again.";
}
