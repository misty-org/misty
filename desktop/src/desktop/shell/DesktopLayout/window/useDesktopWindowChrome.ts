import { hasTauriInternals } from "@/shared/platform/tauri";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { useCallback } from "react";
import {
  useDesktopPlatform,
  useWindowStyleSetup,
} from "@/desktop/shell/DesktopLayout/startup/useDesktopPlatformSetup";
import { useTitlebarPointerHandlers } from "./useTitlebarPointerHandlers";
import { useTitlebarZoom } from "./useTitlebarZoom";
import { useWindowMaximizedState } from "./useWindowMaximizedState";
import { useWindowsSnapLayouts } from "./useWindowsSnapLayouts";

export { shouldSuppressWindowDrag } from "./windowChromeDrag";

export function useDesktopWindowChrome() {
  const desktopPlatform = useDesktopPlatform();
  useWindowStyleSetup();
  const [isWindowMaximized, setIsWindowMaximized] = useWindowMaximizedState();
  const { togglePseudoMaximize, toggleTitlebarMaximize } = useTitlebarZoom(
    desktopPlatform,
    setIsWindowMaximized,
  );
  const { startTitlebarDrag, handleDesktopTitlebarPointerDown, handleTopEdgePointerDown } =
    useTitlebarPointerHandlers(desktopPlatform, togglePseudoMaximize, toggleTitlebarMaximize);
  const minimizeTitlebarWindow = useCallback(() => {
    if (!hasTauriInternals()) return;
    void getCurrentWindow()
      .minimize()
      .catch(() => undefined);
  }, []);
  const closeTitlebarWindow = useCallback(() => {
    if (!hasTauriInternals()) return;
    void getCurrentWindow()
      .close()
      .catch(() => undefined);
  }, []);
  const shouldShowWindowsTitlebarControls =
    desktopPlatform === "windows" || desktopPlatform === "linux";
  const { showSnapLayoutsSoon, cancelSnapLayouts } = useWindowsSnapLayouts(desktopPlatform);

  return {
    desktopPlatform,
    shouldShowWindowsTitlebarControls,
    isWindowMaximized,
    startTitlebarDrag,
    handleDesktopTitlebarPointerDown,
    handleTopEdgePointerDown,
    toggleTitlebarMaximize,
    minimizeTitlebarWindow,
    closeTitlebarWindow,
    showSnapLayoutsSoon,
    cancelSnapLayouts,
  };
}
