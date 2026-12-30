import { useAuth } from "@/features/account";
import { FeatureRail, useRailAutoHide } from "@/desktop/shell/DesktopLayout/navbar/FeatureRail";
import { ChatsViewToggle } from "@/desktop/shell/DesktopLayout/navbar/ModeSidebar";
import { useStatusBarVisibility } from "@/desktop/shell/DesktopLayout/navbar/shell_modes";
import { useShellNavigation } from "@/desktop/shell/DesktopLayout/navbar/use_shell_navigation";
import { PromptLinkHost } from "@/desktop/shell/DesktopLayout/PromptLinkHost";
import { DockingMode } from "./DockingMode";
import { PaneSwapMode } from "./PaneSwapMode";
import { routes } from "@/shell";
import type { TabSide } from "@/shell/docking_layout";
import {
  consumePendingNewWindowRoute,
  dockLeaves,
  findDockLeaf,
  pageHasTabs,
  pageOfRoute,
  startWorkspaceSides,
  useContentBackdrop,
  useWorkspaceStore,
  workspaceSurfaceFromRoute,
  type WorkspaceView,
} from "@/features/app-windows";
import {
  activeLayoutView,
  allLayoutViews,
  releaseWorkspaceViewRouteHistory,
  workspaceTabsById,
} from "@/features/app-windows";
import type { DockSplitDirection } from "@/features/app-windows";
import type { NativeDomainHandler } from "@misty/runtime";
import { lazy, Suspense, useCallback, useEffect, useMemo, useRef, type ReactNode } from "react";
import { useLocation, useNavigate } from "react-router-dom";
import { WorkspaceDockTree } from "./WorkspaceDockTree";
import { PageTabBar } from "./PaneTabs";
import { SidebarDrawer } from "@/desktop/shell/DesktopLayout/navbar/SidebarDrawer";
import { WorkspaceSidebar } from "@/desktop/shell/DesktopLayout/navbar/WorkspaceSidebar";
import {
  AppBadgeSync,
  useSpaceMentionCounting,
} from "@/desktop/shell/DesktopLayout/bottom-bar/attention";
import { WorkspaceTabPanels } from "./WorkspaceTabPanels";
import { TopEdge } from "@/desktop/shell/DesktopLayout/window/TopEdge";
import {
  BottomBarModeContext,
  BottomBarOpenContext,
} from "@/desktop/shell/DesktopLayout/bottom-bar/bottom_bar_open_context";
import { AgentDashboardHost } from "@/desktop/shell/DesktopLayout/usage/AgentDashboardHost";
import { WorkspaceBottomBar } from "@/desktop/shell/DesktopLayout/bottom-bar/WorkspaceBottomBar";
import { WindowBar } from "@/desktop/shell/DesktopLayout/window/WindowBar";
import { WorkspaceSearch } from "@/desktop/shell/DesktopLayout/search/WorkspaceSearch";
import {
  enterSpaceOf,
  openWorkspaceRoute,
  openWorkspaceRouteInTab,
} from "@/desktop/shell/DesktopLayout/navbar/space_navigation";
import { openRouteEvent, type OpenRouteDetail } from "@/shared/lib/open_route";
import { useWindowSpace } from "@/features/spaces";
import type { WorkspaceTab } from "@/features/app-windows";
import { useWorkspaceCanvasShortcuts } from "./use_workspace_canvas_shortcuts";
import { useSpaceLanding } from "@/desktop/shell/DesktopLayout/navbar/use_space_landing";
import { useWorkspaceTabShortcuts } from "./use_workspace_tab_shortcuts";
import { AppWorkspaceShell, cn, PaneFrame } from "@misty/ui";
import { ContentBackdropLayer } from "./ContentBackdropLayer";
import { hasWallpaperEffects, useWallpaperEffects } from "./wallpaper_effects";
import { useSidebarCollapsedStore } from "@/shell/sidebar_collapsed";
import { RailAccount } from "@/desktop/shell/DesktopLayout/account/SidebarAccountBar";
import { useBuddyPanel } from "@/desktop/shell/DesktopLayout/page-agents/buddy_panel_store";

const BuddyPanel = lazy(() =>
  import("@/desktop/shell/DesktopLayout/page-agents/BuddyPanel").then((m) => ({
    default: m.BuddyPanel,
  })),
);

const SpaceToolHost = lazy(() =>
  import("@/features/spaces/rooms/SpaceToolHost").then((m) => ({ default: m.SpaceToolHost })),
);

export function WorkspaceCanvas(props: {
  tabPosition?: TabSide;
  windowsTitlebarControls?: boolean;
  stripAccount?: ReactNode;
  stripCall?: ReactNode;
}) {
  const location = useLocation();
  const navigate = useNavigate();
  const layout = useWorkspaceStore((state) => state.layout);
  const asides = useWorkspaceStore((state) => state.asides);
  const away = useMemo(() => Object.values(asides ?? {}).map((aside) => aside.layout), [asides]);
  const lastUsedTabByGroup = useWorkspaceStore((state) => state.lastUsedViewByGroup);
  const focusTab = useWorkspaceStore((state) => state.focusView);
  const closeTab = useWorkspaceStore((state) => state.closeView);
  const splitPane = useWorkspaceStore((state) => state.splitPane);
  const moveTab = useWorkspaceStore((state) => state.moveView);
  const dockTab = useWorkspaceStore((state) => state.dockView);
  const closePane = useWorkspaceStore((state) => state.closePane);
  const updateSplitRatio = useWorkspaceStore((state) => state.updateSplitRatio);
  const leaves = useMemo(() => dockLeaves(layout.root), [layout.root]);

  useEffect(() => {
    let knownTabs = workspaceTabsById(useWorkspaceStore.getState());
    return useWorkspaceStore.subscribe((state, prev) => {
      if (state.layout === prev.layout && state.asides === prev.asides) return;
      const nextTabs = workspaceTabsById(state);
      for (const tabId of knownTabs.keys()) {
        if (!nextTabs.has(tabId)) releaseWorkspaceViewRouteHistory(tabId);
      }
      knownTabs = nextTabs;
    });
  }, []);

  const navigateToActiveLayoutTab = useCallback(() => {
    const state = useWorkspaceStore.getState();
    const pane =
      findDockLeaf(state.layout.root, state.layout.focusedPaneId) ??
      dockLeaves(state.layout.root)[0];
    const tab =
      pane?.views.find((candidate) => candidate.id === pane.activeViewId) ?? pane?.views[0];
    const route = tab?.route ?? (allLayoutViews(state.layout).length ? null : routes.newTab);
    if (route && `${location.pathname}${location.search}` !== route)
      navigate(route, { replace: true });
  }, [location.pathname, location.search, navigate]);

  const locationRef = useRef(location);
  locationRef.current = location;

  const openTab = useCallback(
    (tab: WorkspaceView) => {
      focusTab(tab.id);
      const current = locationRef.current;
      if (`${current.pathname}${current.search}` !== tab.route)
        navigate(tab.route, { replace: true });
    },
    [focusTab, navigate],
  );

  const followedSavedPages = useRef(false);
  const pendingNewWindowRouteRef = useRef<string | null>(null);
  useEffect(() => {
    if (followedSavedPages.current) return;
    followedSavedPages.current = true;
    const pendingRoute = consumePendingNewWindowRoute();
    if (pendingRoute) {
      pendingNewWindowRouteRef.current = pendingRoute;
      openWorkspaceRoute(pendingRoute, openTab);
      return;
    }
    if (allLayoutViews(useWorkspaceStore.getState().layout).length) navigateToActiveLayoutTab();
  }, [navigateToActiveLayoutTab, openTab]);

  useEffect(() => {
    window.addEventListener("misty:workspace-projection-applied", navigateToActiveLayoutTab);
    return () =>
      window.removeEventListener("misty:workspace-projection-applied", navigateToActiveLayoutTab);
  }, [navigateToActiveLayoutTab]);

  useEffect(() => startWorkspaceSides(), []);

  useEffect(() => {
    let queued = false;
    const tidy = () => {
      if (queued) return;
      queued = true;
      queueMicrotask(() => {
        queued = false;
        useWorkspaceStore.getState().unpackPaneViews();
      });
    };
    tidy();
    return useWorkspaceStore.subscribe((state, before) => {
      if (state.layout.tabs !== before.layout.tabs) tidy();
    });
  }, []);

  const splitWorkspacePane = useCallback(
    (paneId: string, direction: DockSplitDirection, tabId?: string) => {
      const newPaneId = splitPane(paneId, direction, tabId);
      if (newPaneId) window.setTimeout(navigateToActiveLayoutTab, 0);
      return newPaneId;
    },
    [navigateToActiveLayoutTab, splitPane],
  );

  const { user } = useAuth();
  const windowSpace = useWindowSpace();
  const navigation = useShellNavigation(openTab);
  const buildScopeRef = useRef(navigation.scope);
  buildScopeRef.current = navigation.scope;
  const buildToolHandler = useMemo<NativeDomainHandler>(
    () => async (action, input, context) => {
      const { createBuildDomainHandler } =
        await import("@/desktop/shell/DesktopLayout/build-page/build_domain_handler");
      return createBuildDomainHandler(() => buildScopeRef.current)(action, input, context);
    },
    [],
  );
  useSpaceMentionCounting();
  // Only these use the window's sidebar. The other pages have a layout of their own.
  const hideSidebar = ![
    "work",
    "bots",
    "tasks",
    "automations",
    "chats",
    "browser",
  ].includes(navigation.section);
  const collapsed = useSidebarCollapsedStore((s) => s.collapsed);
  const railAutoHide = useRailAutoHide(navigation.mode);
  const compactSidebar = collapsed || hideSidebar;
  const accountInRail = true;
  const sidebarFooter = compactSidebar ? null : props.stripCall;
  const status = useStatusBarVisibility();
  useSpaceLanding(
    windowSpace?.id,
    openTab,
    false,
    Boolean(user),
    navigation.fallback,
    pendingNewWindowRouteRef,
  );
  useEffect(() => {
    const open = (event: Event) => {
      const detail = (event as CustomEvent<OpenRouteDetail>).detail;
      const route = detail?.route;
      if (!route?.startsWith("/")) return;
      const surface = detail?.background ? workspaceSurfaceFromRoute(route) : null;
      if (surface) {
        enterSpaceOf(route);
        useWorkspaceStore.getState().openSurface({ ...surface, route, background: true });
      } else if (detail?.newTab && pageHasTabs(pageOfRoute(route)))
        openWorkspaceRouteInTab(route, openTab);
      else openWorkspaceRoute(route, openTab);
    };
    window.addEventListener(openRouteEvent, open);
    return () => window.removeEventListener(openRouteEvent, open);
  }, [openTab]);

  const closeWorkspaceTab = useCallback(
    (tab: WorkspaceView) => {
      if (closeTab(tab.id)) navigateToActiveLayoutTab();
    },
    [closeTab, navigateToActiveLayoutTab],
  );

  useWorkspaceTabShortcuts(navigateToActiveLayoutTab);
  useWorkspaceCanvasShortcuts({ openTab, splitWorkspacePane });

  const dockTree = (tab: WorkspaceTab, active: boolean) => (
    <div className="flex h-full min-h-0 min-w-0 flex-1 flex-col overflow-hidden">
      <PageTabBar tab={tab} active={active} onOpen={openTab} />
      <div className="min-h-0 flex-1 overflow-hidden">
        <WorkspaceDockTree
          node={tab.root}
          workspaceActive={active}
          focusedPaneId={tab.focusedPaneId}
          lastUsedViewByGroup={lastUsedTabByGroup}
          onOpen={openTab}
          onClose={closeWorkspaceTab}
          onMoveView={moveTab}
          onDockView={dockTab}
          onSplitPane={splitWorkspacePane}
          onClosePane={(paneId) => {
            closePane(paneId);
            navigateToActiveLayoutTab();
          }}
          onResizeSplit={updateSplitRatio}
        />
      </div>
    </div>
  );

  const side = props.tabPosition ?? "left";
  const buddyOpen = useBuddyPanel((state) => state.open);
  // Buddy stands across the page from the navigation, so on the right it shifts both.
  const buddyColumns = side === "right" && buddyOpen ? 1 : 0;
  const contentColumn = side === "right" ? 1 + buddyColumns : 2;
  const sidebarColumn = side === "right" ? 2 + buddyColumns : 1;
  const activeView = activeLayoutView(layout);
  const activeRoute = activeView?.route ?? `${location.pathname}${location.search}`;
  const isStartPage =
    activeRoute === routes.root ||
    activeRoute === routes.newTab ||
    activeRoute === routes.welcome ||
    activeRoute === routes.build;
  const hasBackdrop = useContentBackdrop((state) =>
    Boolean(state.url && state.kind && state.opacity > 0),
  );
  const wallpaperFx = useWallpaperEffects();
  const suppressedByScope = wallpaperFx.startPageOnly && !isStartPage;
  const hasContentBackdrop =
    !suppressedByScope && (hasBackdrop || hasWallpaperEffects(wallpaperFx));
  const { chatsView, setChatsView } = navigation;
  const chatsToggle = useMemo(
    () => <ChatsViewToggle value={chatsView} onChange={setChatsView} />,
    [chatsView, setChatsView],
  );

  return (
    <AppWorkspaceShell
      side={side}
      data-workspace-panes={leaves.length}
      data-shell-mode={navigation.mode}
      data-rail-auto-hide={railAutoHide.enabled || undefined}
      data-rail-only={hideSidebar || undefined}
      data-workspace-backdrop={hasContentBackdrop ? "true" : undefined}
      navigation={
        <SidebarDrawer
          railOnly={hideSidebar}
          side={side}
          gridColumn={sidebarColumn}
          rail={
            <FeatureRail
              autoHide={railAutoHide}
              callSlot={compactSidebar ? props.stripCall : null}
              accountSlot={
                accountInRail && props.stripAccount ? (
                  <RailAccount side={side}>{props.stripAccount}</RailAccount>
                ) : null
              }
              section={navigation.section}
              openSurface={navigation.openSurface}
              side={side}
              onOpen={openTab}
            />
          }
          footer={null}
        >
          {!hideSidebar && (
            <WorkspaceSidebar
              position={side}
              mode={navigation.mode}
              section={navigation.section}
              chatsView={navigation.chatsView}
              chatsToggle={chatsToggle}
              footer={sidebarFooter}
              hasRail
              onOpen={openTab}
            />
          )}
        </SidebarDrawer>
      }
      header={
        <>
          <PaneFrame data-shell-edge="" aria-hidden railSide={side} />
          <TopEdge gridColumn={buddyColumns ? "1 / 3" : contentColumn} side={side} />
          <div
            data-shell-header-row=""
            style={{ gridColumn: "1 / -1", gridRow: 2 }}
            className={cn(
              "flex min-w-0 flex-col",
              side === "left" &&
                !hideSidebar &&
                (railAutoHide.enabled
                  ? "[&>[data-window-toolbar='beside-drawer']]:[--toolbar-rail-width:0px]"
                  : "[&>[data-window-toolbar='beside-drawer']]:[--toolbar-rail-width:var(--app-rail-size)]"),
              side === "left" &&
                !hideSidebar &&
                "[&>[data-window-toolbar='beside-drawer']:not([data-window-toolbar-centered])>.misty-sidebar-head]:min-w-[calc(var(--toolbar-rail-width)+var(--sidebar-min))] [&>[data-window-toolbar='beside-drawer']:not([data-window-toolbar-centered])>.misty-sidebar-head]:justify-center",
            )}
          >
            <WindowBar
              railOnly={hideSidebar}
              gridColumn="1 / -1"
              side={side}
              captionSlot={props.windowsTitlebarControls}
              section={navigation.section}
              onOpen={openTab}
            />
          </div>
        </>
      }
      statusBar={
        status.visible && (
          <BottomBarModeContext.Provider value={navigation}>
            <WorkspaceBottomBar gridColumn="1 / -1" onOpen={openTab} />
          </BottomBarModeContext.Provider>
        )
      }
      floatingPanel={
        buddyOpen ? (
          <Suspense fallback={null}>
            <BuddyPanel
              side={side}
              scope={navigation.scope}
              section={navigation.section}
              route={activeView?.route ?? `${location.pathname}${location.search}`}
              viewTitle={activeView?.title}
              space={windowSpace}
            />
          </Suspense>
        ) : null
      }
    >
      <BottomBarModeContext.Provider value={navigation}>
        {!status.visible && (
          <BottomBarOpenContext.Provider value={openTab}>
            <AgentDashboardHost>{null}</AgentDashboardHost>
          </BottomBarOpenContext.Provider>
        )}
        <WorkspaceTabPanels
          gridColumn={contentColumn}
          sidebarSide={side}
          layout={layout}
          away={away}
          renderTree={dockTree}
        />
      </BottomBarModeContext.Provider>
      <ContentBackdropLayer side={side} isStartPage={isStartPage} />
      <Suspense fallback={null}>
        <SpaceToolHost spaceId={windowSpace?.id} buildHandler={buildToolHandler} />
      </Suspense>
      <PromptLinkHost account={user?.id} spaceId={windowSpace?.id} />
      <PaneSwapMode />
      <DockingMode page={layout.activeTabId} />
      <WorkspaceSearch
        onOpen={openTab}
        path={location.pathname}
        jump={{
          scope: navigation.scope,
          spaceId: windowSpace?.id ?? null,
          current: activeLayoutView(layout)?.id,
          tabs: allLayoutViews(layout),
        }}
      />
      <AppBadgeSync />
    </AppWorkspaceShell>
  );
}
