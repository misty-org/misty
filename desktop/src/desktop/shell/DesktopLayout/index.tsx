import { type AppTab } from "@/shell";
import {
  AccountClosingNotice,
  AccountSuspendedNotice,
  ServerAlertsNotice,
  openSignInSheet,
  SignInSheet,
  useAuth,
} from "@/features/account";
import { blockIfUnsaved } from "@/features/settings";
import { setBrowserWebviewsSuspended } from "@/features/app-windows";
import { useWindowDockingLayout } from "@/features/app-windows";
import { appZoomRenderScale, useAppZoomValue } from "@/shared/hooks/use_app_zoom";
import { cn, Surface } from "@misty/ui";
import { lazy, Suspense, useEffect, useRef, useState } from "react";
import { Outlet } from "react-router-dom";
import { isTopEdgeDragPress } from "./window/window_chrome_drag";
import { useDockingTransition } from "./panes/use_docking_transition";
import { DesktopColors } from "@/features/app-windows";
import { AppearanceShortcuts } from "./settings/AppearanceShortcuts";
import { AccountIsland } from "./account/AccountIsland";
import { AppNoticePublisher } from "@/setup/AppNoticePublisher";
import { StandaloneRouteSurface } from "./panes/StandaloneRouteSurface";
import * as styles from "./styles";
import { useDesktopBootstrap } from "./startup/use_desktop_bootstrap";
import { useDesktopFrameStyle } from "./window/use_desktop_frame_style";
import { useDesktopRouteEffects } from "./startup/use_desktop_route_effects";
import { useDesktopShortcuts } from "./use_desktop_shortcuts";
import { SharedWaitingWatch } from "./build-page/shared/shared_waiting";
import { useWorkSync } from "./build-page/work_sync";
import { useBotChatsSync } from "./bots/bot_chats";
import { useBotSync, useConversationSync } from "./build-page/workspaces/conversation_sync";
import { useDesktopTitlebarGeometry } from "./window/use_desktop_titlebar_geometry";
import { useDesktopWindowChrome } from "./window/use_desktop_window_chrome";
import {
  useOtherWindowsHiddenWhileAddingAccount,
  useSignedOutWindow,
} from "./window/use_signed_out_window";
import { useStrayBrowserPages } from "./startup/use_stray_browser_pages";
import { useSettingsOverlay } from "./settings/use_settings_overlay";
import { WindowsTitlebarControls } from "./window/WindowsTitlebarControls";
import { useCaptionSlot } from "./window/use_caption_slot";
import { WorkspaceCanvas } from "./panes/WorkspaceCanvas";

const CallDock = lazy(() =>
  import("@/features/voice/calls/CallDock").then((module) => ({ default: module.CallDock })),
);
const PresenceRoot = lazy(() =>
  import("@/features/presence/PresenceRoot").then((module) => ({ default: module.PresenceRoot })),
);
const WorktreeAutoCleanup = lazy(() =>
  import("./build-page/WorktreeAutoCleanup").then((module) => ({
    default: module.WorktreeAutoCleanup,
  })),
);
const SignOutSheet = lazy(() =>
  import("@/features/account/sign-in-sheet/SignOutSheet").then((module) => ({
    default: module.SignOutSheet,
  })),
);
const DeviceApprovalDialog = lazy(() =>
  import("@/features/account/devices/DeviceApprovalDialog").then((module) => ({
    default: module.DeviceApprovalDialog,
  })),
);
const DesktopShellOverlays = lazy(() =>
  import("./DesktopShellOverlays").then((module) => ({ default: module.DesktopShellOverlays })),
);
export function DesktopLayout(props: { getRouteId: (pathname: string) => AppTab }) {
  useStrayBrowserPages();
  useEffect(() => {
    const timer = window.setTimeout(
      () => document.documentElement.removeAttribute("data-misty-booting"),
      550,
    );
    return () => window.clearTimeout(timer);
  }, []);
  const { user, refreshUser, sessionExpired } = useAuth();
  const { location, navigate, lastAppRoute, lastNonSettingsRouteRef } = useDesktopBootstrap({
    getRouteId: props.getRouteId,
  });
  const {
    desktopPlatform,
    shouldShowWindowsTitlebarControls,
    isWindowMaximized,
    handleDesktopTitlebarPointerDown,
    handleTopEdgePointerDown,
    toggleTitlebarMaximize,
    minimizeTitlebarWindow,
    closeTitlebarWindow,
    showSnapLayoutsSoon,
    cancelSnapLayouts,
  } = useDesktopWindowChrome();
  const appZoom = appZoomRenderScale(useAppZoomValue());
  useDesktopFrameStyle();

  const [accountMenuOpen, setAccountMenuOpen] = useState(false);
  const docking = useWindowDockingLayout();
  const {
    settingsOpen,
    setSettingsOpen,
    openSettingsOverlay,
    closeSettingsOverlay,
    openAccountSettings,
  } = useSettingsOverlay({ refreshUser });
  useDesktopRouteEffects({
    location,
    navigate,
    lastAppRoute,
    lastNonSettingsRouteRef,
    openSettingsOverlay,
  });
  useDesktopShortcuts({ openSettingsOverlay, signedIn: Boolean(user) });
  useWorkSync(Boolean(user));
  useConversationSync(user?.id ?? "", Boolean(user));
  useBotSync(user?.id ?? "", Boolean(user));
  useBotChatsSync(user?.id ?? "", Boolean(user));

  useEffect(() => {
    setBrowserWebviewsSuspended(accountMenuOpen || settingsOpen, "shell-overlay");
    return () => setBrowserWebviewsSuspended(false, "shell-overlay");
  }, [accountMenuOpen, settingsOpen]);

  useEffect(() => setAccountMenuOpen(false), [docking]);

  // Warm core Space page chunks and Library office WASM engines quietly after the shell settles
  // so opening Chat, Projects, or Library never pays cold lazy-load latency.
  useEffect(() => {
    if (!user) return;
    const chunksTimer = window.setTimeout(() => {
      void import("@/features/spaces/overview/SpaceSectionView")
        .then((mod) =>
          Promise.all([
            mod.preloadSpaceSection("chat"),
            mod.preloadSpaceSection("tasks"),
            mod.preloadSpaceSection("artifacts"),
          ]),
        )
        .catch(() => undefined);
    }, 300);
    const timer = window.setTimeout(() => {
      void import("@/features/spaces/library/library_warmup")
        .then((mod) => mod.warmLibraryAll())
        .catch(() => undefined);
    }, 1500);
    return () => {
      window.clearTimeout(chunksTimer);
      window.clearTimeout(timer);
    };
  }, [user]);
  const shellRef = useRef<HTMLElement>(null);
  useDockingTransition(shellRef, `${docking.navigation}:${docking.tabs}`);

  const shouldShowWindowsControls = shouldShowWindowsTitlebarControls;
  const captionSlot = useCaptionSlot(shellRef, shouldShowWindowsControls);
  const {
    isAuthRoute,
    standaloneRouteTitle,
    windowsTitlebarControlsRef,
    titlebarNavigationGeometry,
    geometry,
  } = useDesktopTitlebarGeometry({
    shellRef,
    pathname: location.pathname,
    docking,
    shouldShowWindowsControls,
    captionInline: Boolean(captionSlot),
    appZoom,
  });
  useSignedOutWindow(isAuthRoute);
  useOtherWindowsHiddenWhileAddingAccount(
    isAuthRoute && Boolean((location.state as { addingAccount?: boolean } | null)?.addingAccount),
  );
  const stripCall = !isAuthRoute ? (
    <Suspense fallback={null}>
      <CallDock />
    </Suspense>
  ) : null;
  const stripAccount = !isAuthRoute ? (
    <>
      <AccountIsland
        inRail
        open={accountMenuOpen}
        onOpenChange={(open) => {
          if (open) {
            if (blockIfUnsaved()) return;
            setSettingsOpen(false);
          }
          setAccountMenuOpen(open);
        }}
        onOpenAccountSettings={openAccountSettings}
        settingsOpen={settingsOpen || location.pathname.startsWith("/settings")}
        onSettingsClick={openSettingsOverlay}
        sessionExpired={sessionExpired}
        onSignIn={(again) =>
          again ? openSignInSheet("expired", user?.email) : openSignInSheet("account")
        }
      />
    </>
  ) : null;
  return (
    <Surface
      as="main"
      tone="chrome"
      ref={shellRef}
      className={cn(
        "misty-docking-frame",
        "relative isolate grid h-full min-h-0 overflow-hidden",
        "animate-[misty-fade-in_350ms_cubic-bezier(0.4,0,0.2,1)_both] motion-reduce:animate-none",
        "transition-[grid-template-columns,grid-template-rows]",
        styles.navigatorMotionClass,
      )}
      style={
        isAuthRoute
          ? {
              gridTemplateColumns: "minmax(0, 1fr)",
              gridTemplateRows: "calc(var(--spacing) * 9.5) minmax(0, 1fr)",
            }
          : geometry.frame
      }
      data-misty-desktop-frame
      data-rail-flush={!isAuthRoute && geometry.railFlush ? "true" : undefined}
      data-navigation-position={docking.navigation}
      data-tab-position={docking.tabs}
      onPointerDown={(event) => {
        const target = event.target instanceof Element ? event.target : null;
        if (target?.closest("[data-misty-window-titlebar-region='true']")) {
          handleDesktopTitlebarPointerDown(event);
          return;
        }
        if (shellRef.current?.contains(target) && isTopEdgeDragPress(event))
          handleTopEdgePointerDown(event);
      }}
    >
      <header
        className={cn(
          "absolute inset-x-0 top-0 z-[var(--stack-pane-top)] h-[var(--shell-titlebar,calc(var(--spacing)*9.5))]",
          isAuthRoute ? "pointer-events-auto border-b-0 bg-transparent" : "pointer-events-none",
        )}
        data-shared-chrome={!isAuthRoute}
        onPointerDown={handleDesktopTitlebarPointerDown}
      >
        {shouldShowWindowsControls ? (
          <WindowsTitlebarControls
            systemGlyphs={desktopPlatform === "windows"}
            slot={captionSlot}
            controlsRef={windowsTitlebarControlsRef}
            scale={titlebarNavigationGeometry.scale}
            isWindowMaximized={isWindowMaximized}
            minimizeTitlebarWindow={minimizeTitlebarWindow}
            closeTitlebarWindow={closeTitlebarWindow}
            toggleTitlebarMaximize={toggleTitlebarMaximize}
            showSnapLayoutsSoon={showSnapLayoutsSoon}
            cancelSnapLayouts={cancelSnapLayouts}
          />
        ) : null}
      </header>

      <Surface
        as="section"
        tone={isAuthRoute ? "none" : "page"}
        className={cn(
          "route-shell relative z-10 min-h-0 min-w-0 overflow-hidden",
          isAuthRoute && "bg-window-chrome",
        )}
        style={isAuthRoute ? { gridColumn: 1, gridRow: 2 } : geometry.content}
        data-misty-route-shell
      >
        {!isAuthRoute ? <AppNoticePublisher /> : null}

        {isAuthRoute ? (
          <Outlet />
        ) : standaloneRouteTitle ? (
          <StandaloneRouteSurface title={standaloneRouteTitle}>
            <Outlet />
          </StandaloneRouteSurface>
        ) : (
          <WorkspaceCanvas
            windowsTitlebarControls={shouldShowWindowsControls}
            tabPosition={docking.tabs}
            stripAccount={stripAccount}
            stripCall={stripCall}
          />
        )}
      </Surface>

      {!isAuthRoute &&
        user &&
        !settingsOpen &&
        !accountMenuOpen &&
        !location.pathname.startsWith("/settings") && <AppearanceShortcuts key={user.id} />}
      {!isAuthRoute && user ? <DesktopColors /> : null}
      <SignInSheet />
      <AccountSuspendedNotice />
      <AccountClosingNotice />
      {!isAuthRoute && user ? <ServerAlertsNotice /> : null}
      {!isAuthRoute && user ? (
        <SharedWaitingWatch key={user.id} route={`${location.pathname}${location.search}`} />
      ) : null}
      <Suspense fallback={null}>
        {user ? <WorktreeAutoCleanup /> : null}
        {!isAuthRoute && user ? <SignOutSheet /> : null}
        {!isAuthRoute && user ? <DeviceApprovalDialog /> : null}
        {!isAuthRoute ? <PresenceRoot key={user?.id ?? "signed-out"} accountId={user?.id} /> : null}
        {!isAuthRoute ? (
          <DesktopShellOverlays
            settingsOpen={settingsOpen}
            onCloseSettings={closeSettingsOverlay}
            userId={user?.id}
          />
        ) : null}
      </Suspense>
    </Surface>
  );
}
