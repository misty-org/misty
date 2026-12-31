import type { DesktopPlatform } from "@/desktop/shell/desktop-state";
import {
  enableModernWindowStyle,
  sideTabTrafficLightNudgeX,
  trafficLightOffsetDefault,
  trafficLightRestY,
} from "@/native";
import { useWindowDockingLayout } from "@/features/app-windows";
import {
  dockingMetrics,
  windowToolbarCenter,
} from "@/desktop/shell/DesktopLayout/panes/dockingGeometry";
import { uiPx } from "@misty-ui/desktop";
import { hasTauriInternals } from "@/shared/platform/tauri";
import { getCurrentWebview } from "@tauri-apps/api/webview";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { platform as osPlatform } from "@/shared/platform/os";
import { useEffect, useState } from "react";

export function useDesktopPlatform() {
  const [desktopPlatform, setDesktopPlatform] = useState<DesktopPlatform>("unknown");
  useEffect(() => {
    if (!hasTauriInternals()) {
      setDesktopPlatform("browser");
      return;
    }
    try {
      setDesktopPlatform(osPlatform() as DesktopPlatform);
    } catch {
      setDesktopPlatform("unknown");
    }
  }, []);
  return desktopPlatform;
}

export function useWindowStyleSetup() {
  const { tabs } = useWindowDockingLayout();
  const { edge, sideTabInset, spaceBar } = dockingMetrics;
  useEffect(() => {
    if (!hasTauriInternals()) return;
    let disposed = false;
    const configureWindow = async () => {
      const shell = document.querySelector<HTMLElement>(".misty-docking-frame");
      const drawerButtonCenter = tabs === "left" ? windowToolbarCenter(shell) : null;
      const verticalDrawerOffset =
        drawerButtonCenter !== null ? drawerButtonCenter - trafficLightRestY : sideTabInset;
      const verticalOffset =
        tabs === "left" ? verticalDrawerOffset : uiPx(edge + spaceBar / 2) - trafficLightRestY;
      await enableModernWindowStyle(getCurrentWindow(), {
        x: trafficLightOffsetDefault.x + (tabs === "left" ? sideTabTrafficLightNudgeX : 0),
        y: trafficLightOffsetDefault.y + verticalOffset,
      });
      if (disposed) return;
      if (osPlatform() !== "macos") await getCurrentWebview().setAutoResize(true);
    };
    void configureWindow().catch(() => undefined);
    return () => {
      disposed = true;
    };
  }, [edge, sideTabInset, spaceBar, tabs]);
}
