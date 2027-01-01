import { cn, Surface, Text } from "@misty-ui/desktop";
import { RenderErrorBoundary } from "@app/desktop-shell/RenderErrorBoundary";
import { AuthProvider, useAuth } from "@features/account";
import { loadAgentReviews } from "@features/build/lazyParts";
import { useNativeSessionStore } from "@features/account";
import { ConfirmThisDevice, DevicePreferencesBridge, SecurityNotices } from "@features/account";
import { useDocumentAppAppearance } from "@features/settings";
import { useShortcutHandler } from "@features/settings/shortcuts";
import { ShortcutRuntime } from "@app/setup/ShortcutRuntime";
import { HostAlerts } from "@features/agents";
import { TrayVisibility } from "@app/windows";
import { useAppZoom } from "@shared/hooks/useAppZoom";
import { hasTauriInternals } from "@shared/platform/tauri";
import { platform as osPlatform } from "@shared/platform/os";
import { useEffect, useRef } from "react";
import { Outlet, useNavigate } from "react-router-dom";
import { useShallow } from "zustand/react/shallow";
import { installMistyDeepLinkHandler } from "@app/routing/deepLinks";
function AppZoomController() {
  const appZoom = useAppZoom();
  useShortcutHandler("app.zoom_in", appZoom.zoomIn);
  useShortcutHandler("app.zoom_out", appZoom.zoomOut);
  useShortcutHandler("app.zoom_reset", appZoom.resetZoom);
  return <AppZoomIndicator visible={appZoom.indicatorVisible} percent={appZoom.zoomPercent} />;
}

export function RootLayout(props: {
  isDeepLinkRouteAllowed: (route: string) => boolean;
  resolveAuthDeepLinkRoute: () => string;
}) {
  const navigate = useNavigate();
  useDocumentAppAppearance();
  const setupLoadStarted = useRef(false);
  const { loadSystem } = useNativeSessionStore(
    useShallow((state) => ({
      loadSystem: state.loadSystem,
    })),
  );
  useEffect(
    () =>
      installMistyDeepLinkHandler(
        navigate,
        props.isDeepLinkRouteAllowed,
        props.resolveAuthDeepLinkRoute,
      ),
    [navigate, props.isDeepLinkRouteAllowed, props.resolveAuthDeepLinkRoute],
  );
  useEffect(() => {
    if (!hasTauriInternals()) return;
    try {
      document.documentElement.dataset.osPlatform = osPlatform();
    } catch {}
  }, []);
  useEffect(() => {
    if (!hasTauriInternals()) return;
    if (setupLoadStarted.current) return;
    setupLoadStarted.current = true;
    void loadSystem();
  }, [loadSystem]);
  // Runs are watched from the start: an agent may change files before anybody opens one.
  useEffect(() => {
    if (!hasTauriInternals()) return;
    let stop: (() => void) | undefined;
    let left = false;
    void loadAgentReviews().then((reviews) => {
      if (!left) stop = reviews.watchAgentEdits();
    });
    return () => {
      left = true;
      stop?.();
    };
  }, []);
  return (
    <>
      <AuthProvider>
        <DevicePreferencesBridge />
        <SecurityNotices />
        <ConfirmThisDevice />
        <ShortcutRuntime />
        <HostAlerts />
        <TrayVisibility />
        <RenderErrorBoundary>
          <AuthenticatedTreeOutlet />
        </RenderErrorBoundary>
      </AuthProvider>
      <AppZoomController />
    </>
  );
}
function AuthenticatedTreeOutlet() {
  const { outletKey } = useAuth();
  return <Outlet key={outletKey} />;
}
function AppZoomIndicator(props: { visible: boolean; percent: number }) {
  return (
    <Surface
      tone="card"
      edge="hairline"
      radius="lg"
      className={cn(
        "pointer-events-none fixed inset-x-0 top-10 layer-dialog-backdrop mx-auto w-fit",
        "px-3 py-1.5 transition duration-150",
        props.visible ? "translate-y-0 opacity-100" : "-translate-y-2 opacity-0",
      )}
      role="status"
      aria-live="polite"
      aria-hidden={!props.visible}
    >
      <Text bare size="control" weight="semibold" tone="default">
        {props.percent}%
      </Text>
    </Surface>
  );
}
