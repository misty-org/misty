import { useAuth } from "@/features/account";
import { useDirectorySync } from "@/features/spaces/messages";
import { FeatureRail, useRailAutoHide } from "./FeatureRail";
import { ChatsViewToggle } from "./ModeSidebar";
import { pageContextKey, updatePageSpaceContext } from "./page_space_context";
import { useNavigationOwner, useStatusBarVisibility } from "./shell_modes";
import { useShellNavigation } from "./use_shell_navigation";
import { PromptLinkHost } from "./PromptLinkHost";
import { PaneSwapMode } from "./PaneSwapMode";
import { routes, startsWithLocalDraft } from "@/shell";
import { agentDraftRoute, agentDraftsPath } from "@/shared/lib/agent_draft_route";
import type { TabSide } from "@/shell/docking_layout";
import {
  dockLeaves,
  findDockLeaf,
  startWorkspaceSides,
  useContentBackdrop,
  useWorkspaceStore,
  workspaceSurfaceFromRoute,
  type WorkspaceView,
} from "@/features/app-windows";
import { activeLayoutView, allLayoutViews } from "@/features/app-windows";
import type { DockSplitDirection } from "@/features/app-windows";
import { useCallback, useEffect, useMemo, useRef, type ReactNode } from "react";
import { useLocation, useNavigate } from "react-router-dom";
import { WorkspaceDockTree } from "./WorkspaceDockTree";
import { SidebarDrawer } from "./SidebarDrawer";
import { WorkspaceSidebar } from "./WorkspaceSidebar";
import { AppBadgeSync } from "./attention";
import { WorkspaceTabPanels } from "./WorkspaceTabPanels";
import { TopEdge } from "./TopEdge";
import { BottomBarModeContext, BottomBarOpenContext } from "./bottom_bar_open_context";
import { AgentDashboardHost } from "./AgentDashboardHost";
import { WorkspaceBottomBar } from "./WorkspaceBottomBar";
import { WorkspaceCommands } from "./workbench/workspaces/WorkspaceCommands";
import { WindowBar } from "./WindowBar";
import { WorkspaceSearch } from "./search/WorkspaceSearch";
import { openWorkspaceRoute } from "./space_navigation";
import {
  AgentSettingsDialog,
  openAgentThread,
  ThreadPreviewMiniPlayer,
  TrayAgentsSync,
} from "@/features/agents";
import { useThreadWindowRoutes } from "@/features/agents";
import { openRouteEvent, type OpenRouteDetail } from "@/shared/lib/open_route";
import {
  spaceArtifactsPath,
  spaceChatPath,
  useCanvasTools,
  useMistyDomainTools,
  useSpacesStore,
  useWhiteboardTools,
  useWindowSpace,
} from "@/features/spaces";
import type { WorkspaceTab } from "@/features/app-windows";
import { useWorkspaceCanvasShortcuts } from "./use_workspace_canvas_shortcuts";
import { useSpaceLanding } from "./use_space_landing";
import { useProjectlessDraftShortcut } from "./use_projectless_draft_shortcut";
import { useWorkspaceTabShortcuts } from "./use_workspace_tab_shortcuts";
import { disposeWorkspaceTab, workspaceTabsById } from "./workspace_view_lifecycle";
import { AppWorkspaceShell, PaneFrame } from "@misty/ui";
import { ContentBackdropLayer } from "./ContentBackdropLayer";
import { useDesktopToolkitHost } from "./WorkspaceRightSidebarPanels";
import { useSidebarCollapsedStore } from "@/shell/sidebar_collapsed";
import { RailAccount } from "./SidebarAccountBar";
import { CallAudioControls } from "@/features/voice";
import { ComputerUseButton } from "./ComputerUseButton";
import { NowPlayingButton, SidebarNowPlaying } from "./SidebarNowPlaying";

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
    return useWorkspaceStore.subscribe((state) => {
      const nextTabs = workspaceTabsById(state);
      for (const [tabId, tab] of knownTabs) {
        if (!nextTabs.has(tabId)) disposeWorkspaceTab(tab);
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

  const followedSavedPages = useRef(false);
  const draftFirst = location.pathname === routes.root && startsWithLocalDraft();
  useEffect(() => {
    if (followedSavedPages.current) return;
    followedSavedPages.current = true;
    if (draftFirst || agentDraftRoute(location.pathname)) return;
    if (allLayoutViews(useWorkspaceStore.getState().layout).length) navigateToActiveLayoutTab();
  }, [navigateToActiveLayoutTab, location.pathname, draftFirst]);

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
        useWorkspaceStore.getState().keepOnePerPage();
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

  const openTab = useCallback(
    (tab: WorkspaceView) => {
      focusTab(tab.id);
      if (`${location.pathname}${location.search}` !== tab.route)
        navigate(tab.route, { replace: true });
    },
    [focusTab, location.pathname, location.search, navigate],
  );

  const { user } = useAuth();
  const { account, profile, windowId } = useNavigationOwner();
  useDirectorySync(user?.id ?? "");
  const windowSpace = useWindowSpace();
  const defaultSpaceId = useSpacesStore((s) => s.spaces[0]?.id ?? null);
  const navigation = useShellNavigation(openTab);
  // Tasks, Hub, and Library use full-width center canvas; Work keeps its sidebar.
  const hideSidebar =
    navigation.section === "tasks" ||
    navigation.section === "hub" ||
    navigation.section === "library";
  const collapsed = useSidebarCollapsedStore((s) => s.collapsed);
  const railAutoHide = useRailAutoHide(navigation.mode);
  const compactSidebar = collapsed || hideSidebar;
  const accountInRail = true;
  const sidebarFooter = !compactSidebar ? (
    <>
      {navigation.section === "browser" ? <SidebarNowPlaying onOpen={openTab} /> : null}
      {props.stripCall}
    </>
  ) : null;
  const status = useStatusBarVisibility();
  useSpaceLanding(
    windowSpace?.id,
    openTab,
    Boolean(windowSpace?.is_personal),
    Boolean(user),
    draftFirst && windowSpace?.id ? agentDraftsPath : navigation.fallback,
  );
  useCanvasTools(windowSpace?.id);
  useWhiteboardTools(windowSpace?.id);
  useMistyDomainTools(windowSpace?.id);
  useEffect(() => {
    const open = (event: Event) => {
      const detail = (event as CustomEvent<OpenRouteDetail>).detail;
      const route = detail?.route;
      if (!route?.startsWith("/")) return;
      const surface = detail?.background ? workspaceSurfaceFromRoute(route) : null;
      if (surface)
        useWorkspaceStore.getState().openSurface({ ...surface, route, background: true });
      else openWorkspaceRoute(route, openTab);
    };
    window.addEventListener(openRouteEvent, open);
    return () => window.removeEventListener(openRouteEvent, open);
  }, [openTab]);

  useProjectlessDraftShortcut(user?.id ?? "", windowSpace?.id ?? "");
  useThreadWindowRoutes(user?.id ?? "", windowSpace?.id ?? "");

  const closeWorkspaceTab = useCallback(
    (tab: WorkspaceView) => {
      if (closeTab(tab.id)) navigateToActiveLayoutTab();
    },
    [closeTab, navigateToActiveLayoutTab],
  );

  useWorkspaceTabShortcuts(navigateToActiveLayoutTab);
  useWorkspaceCanvasShortcuts({ openTab, splitWorkspacePane });

  const dockTree = (tab: WorkspaceTab, active: boolean) => (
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
  );

  const side = props.tabPosition ?? "left";
  const contentColumn = side === "right" ? 1 : 2;
  const sidebarColumn = side === "right" ? 2 : 1;
  useDesktopToolkitHost();
  const hasContentBackdrop = useContentBackdrop((state) => Boolean(state.url && state.opacity > 0));
  const activeContextSpaceId =
    navigation.section === "library"
      ? (navigation.pageContext.librarySpaceId ?? defaultSpaceId)
      : (navigation.pageContext.chatsSpaceId ?? defaultSpaceId);
  const handleSelectContextSpace = useCallback(
    (next: string | null) => {
      const target = next ?? defaultSpaceId;
      const key = account ? pageContextKey(account, profile, windowId) : "";
      if (navigation.section === "library") {
        if (key) updatePageSpaceContext(key, { librarySpaceId: target });
        openWorkspaceRoute(target ? spaceArtifactsPath(target) : "/library", openTab);
      } else {
        if (key) updatePageSpaceContext(key, { chatsSpaceId: target, chatsView: "channels" });
        openWorkspaceRoute(target ? spaceChatPath(target) : "/chats", openTab);
      }
    },
    [account, defaultSpaceId, navigation.section, openTab, profile, windowId],
  );
  const chatsToggle = (
    <ChatsViewToggle value={navigation.chatsView} onChange={navigation.setChatsView} />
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
              accountSlot={
                accountInRail && props.stripAccount ? (
                  <RailAccount side={side}>{props.stripAccount}</RailAccount>
                ) : null
              }
              mode={navigation.mode}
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
              contextSpaceId={activeContextSpaceId}
              onSelectContextSpace={handleSelectContextSpace}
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
          <TopEdge gridColumn={contentColumn} side={side} />
          <WindowBar
            railOnly={hideSidebar}
            gridColumn="1 / -1"
            side={side}
            captionSlot={props.windowsTitlebarControls}
            tray={
              <div className="flex items-center gap-1.5" data-misty-window-drag-block="true">
                {compactSidebar ? props.stripCall : null}
                <NowPlayingButton onOpen={openTab} />
                <ComputerUseButton />
                <CallAudioControls menuSide="bottom" joined />
              </div>
            }
            section={navigation.section}
            onOpen={openTab}
          />
        </>
      }
      statusBar={
        status.visible && (
          <BottomBarModeContext.Provider value={navigation}>
            <WorkspaceBottomBar gridColumn="1 / -1" onOpen={openTab} />
          </BottomBarModeContext.Provider>
        )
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
      <ContentBackdropLayer side={side} />
      <BottomBarModeContext.Provider value={navigation}>
      </BottomBarModeContext.Provider>
      <BottomBarModeContext.Provider value={navigation}>
        <WorkspaceCommands onOpen={openTab} />
      </BottomBarModeContext.Provider>
      <PromptLinkHost account={user?.id} space={windowSpace} />
      <PaneSwapMode />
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
      <TrayAgentsSync
        onOpenChat={(agentId, chatId) =>
          openAgentThread(agentId, chatId, (route) => openWorkspaceRoute(route, openTab))
        }
      />
      <AgentSettingsDialog />
      <ThreadPreviewMiniPlayer onOpenRoute={(route) => openWorkspaceRoute(route, openTab)} />
    </AppWorkspaceShell>
  );
}
