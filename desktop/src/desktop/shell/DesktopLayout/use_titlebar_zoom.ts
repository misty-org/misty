import type { DesktopPlatform } from "@/desktop/shell/desktop-state";
import { hasTauriInternals } from "@/shared/platform/tauri";
import { invoke } from "@tauri-apps/api/core";
import { getCurrentWindow } from "@tauri-apps/api/window";
import type { Dispatch, SetStateAction } from "react";
import { useCallback } from "react";
import { isSignedOutWindowLocked } from "./use_signed_out_window";

export function useTitlebarZoom(
  desktopPlatform: DesktopPlatform,
  setIsWindowMaximized: Dispatch<SetStateAction<boolean>>,
) {
  const togglePseudoMaximize = useCallback(async () => {
    if (!hasTauriInternals() || isSignedOutWindowLocked()) return;
    if (await getCurrentWindow().isFullscreen()) return;
    setIsWindowMaximized(await invoke<boolean>("window_zoom_toggle"));
  }, [setIsWindowMaximized]);
  const toggleTitlebarMaximize = useCallback(async () => {
    if (!hasTauriInternals() || isSignedOutWindowLocked()) return;
    if (desktopPlatform === "windows" || desktopPlatform === "linux") {
      const window = getCurrentWindow();
      await window.toggleMaximize();
      setIsWindowMaximized(await window.isMaximized());
      return;
    }
    await togglePseudoMaximize();
  }, [desktopPlatform, togglePseudoMaximize, setIsWindowMaximized]);
  return { togglePseudoMaximize, toggleTitlebarMaximize };
}
