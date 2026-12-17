import { useAuth } from "@/features/account";
import { useDirectorySync } from "@/features/spaces/messages";
import { FeatureRail, useRailAutoHide } from "./FeatureRail";
import { SpaceSwitcher } from "./SpaceSwitcher";
import { useStatusBarVisibility } from "./shell_modes";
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
  type WorkspaceView,
} from "@/features/app-windows";
import { activeLayoutView, allLayoutViews } from "@/features/app-windows";
import type { DockSplitDirection } from "@/features/app-windows";
import { useCallback, useEffect, useMemo, useRef, useState, type ReactNode } from "react";
import { useLocation, useNavigate } from "react-router-dom";
import { WorkspaceDockTree } from "./WorkspaceDockTree";
import { SidebarDrawer } from "./SidebarDrawer";
import { WorkspaceSidebar } from "./WorkspaceSidebar";
import { useClearTabsShortcut } from "./UseClearTabsShortcut";
import { AppBadgeSync } from "./attention";
import { WorkspaceTabPanels } from "./WorkspaceTabPanels";
import { TopEdge } from "./TopEdge";
import { BottomBarModeContext, BottomBarOpenContext } from "./bottom_bar_open_context";
import { AgentDashboardHost } from "./AgentDashboardHost";
import { WorkspaceBottomBar } from "./WorkspaceBottomBar";
import { HiddenFloatingTerminal } from "./FloatingTerminalStatus";
import { WorkspaceCommands } from "./workbench/workspaces/WorkspaceCommands";
import { WorkspaceTabBar } from "./WorkspaceTabBar";
import { WorkspaceSearch } from "./search/WorkspaceSearch";
import { openWorkspaceRoute, openWorkspaceRouteIn } from "./space_navigation";
import {
  AgentSettingsDialog,
  openAgentThread,
  ThreadPreviewMiniPlayer,
  TrayAgentsSync,
  useTerminalSurface,
} from "@/features/agents";
import { useThreadWindowRoutes } from "@/features/agents";
import { openRouteEvent } from "@/shared/lib/open_route";
import {
  useCanvasTools,
  useMistyDomainTools,
  useWhiteboardTools,
  useWindowSpace,
} from "@/features/spaces";
import type { WorkspaceTab } from "@/features/app-windows";
import { useWorkspaceCanvasShortcuts } from "./use_workspace_canvas_shortcuts";
import { useSpaceLanding } from "./use_space_landing";
import { useProjectlessDraftShortcut } from "./use_projectless_draft_shortcut";
import { useWorkspaceTabShortcuts } from "./use_workspace_tab_shortcuts";
import { disposeWorkspaceTab, workspaceTabsById } from "./workspace_view_lifecycle";
import { AppWorkspaceShell, IconButton, PaneFrame, TerminalTitleSlot } from "@misty/ui";
import { PanelRight } from "lucide-react";
import { ContentBackdropLayer } from "./ContentBackdropLayer";
import {
  toggleRightSidebar,
  useRightSidebarState,
  WorkspaceRightSidebar,
} from "./WorkspaceRightSidebar";
import { useSidebarCollapsedStore } from "@/shell/sidebar_collapsed";
import { RailAccount, SidebarAccountBar } from "./SidebarAccountBar";
import { SidebarNowPlaying } from "./SidebarNowPlaying";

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
  useDirectorySync(user?.id ?? "");
  const windowSpace = useWindowSpace();
  const navigation = useShellNavigation(openTab);
  // Shell always renders misty-tui directly; leave the feature rail
  // available without changing the user's saved sidebar size or visibility.
  const railOnly = navigation.terminalFocused;
  const [terminalTitle, setTerminalTitle] = useState<HTMLDivElement | null>(null);
  const collapsed = useSidebarCollapsedStore((s) => s.collapsed);
  const workbench = navigation.mode === "workbench";
  const railAutoHide = useRailAutoHide(navigation.mode);
  const compactSidebar = collapsed || railOnly;
  const accountInRail = true;
  const sidebarFooter = !compactSidebar ? (
    <>
      <SidebarNowPlaying onOpen={openTab} />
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
      const detail = (event as CustomEvent<{ route?: string; newTab?: boolean }>).detail;
      const route = detail?.route;
      if (!route?.startsWith("/")) return;
      if (detail?.newTab) openWorkspaceRouteIn(route, "tab", openTab);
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
  useClearTabsShortcut();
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
  const railSpaceSwitcher = <SpaceSwitcher side={side} compact />;
  const rightSidebarOpen = useRightSidebarState(navigation.scope).open;
  const hasContentBackdrop = useContentBackdrop((state) => Boolean(state.url && state.opacity > 0));

  return (
    <AppWorkspaceShell
      side={side}
      data-workspace-panes={leaves.length}
      data-shell-mode={navigation.mode}
      data-rail-auto-hide={railAutoHide.enabled || undefined}
      data-rail-only={railOnly || undefined}
      data-workspace-backdrop={hasContentBackdrop ? "true" : undefined}
      navigation={
        <SidebarDrawer
          railOnly={railOnly}
          side={side}
          gridColumn={sidebarColumn}
          rail={
            <FeatureRail
              autoHide={railAutoHide}
              spaceSlot={railSpaceSwitcher}
              accountSlot={
                accountInRail && props.stripAccount ? (
                  <RailAccount side={side} call={compactSidebar ? props.stripCall : null}>
                    {props.stripAccount}
                  </RailAccount>
                ) : null
              }
              mode={navigation.mode}
              openSurface={navigation.openSurface}
              side={side}
              onOpen={openTab}
            />
          }
          footer={null}
        >
          {!railOnly && (
            <WorkspaceSidebar
              position={side}
              mode={navigation.mode}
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
          <WorkspaceTabBar
            railOnly={railOnly}
            rightSidebarToggle={
              !railOnly ? (
                <IconButton
                  label={rightSidebarOpen ? "Close right sidebar" : "Open right sidebar"}
                  variant={rightSidebarOpen ? "soft" : "quiet"}
                  onClick={() => toggleRightSidebar(navigation.scope)}
                >
                  <PanelRight />
                </IconButton>
              ) : null
            }
            terminalTools={railOnly && <TerminalTitleSlot ref={setTerminalTitle} />}
            gridColumn="1 / -1"
            side={side}
            captionSlot={props.windowsTitlebarControls}
            onOpen={openTab}
            onClosed={navigateToActiveLayoutTab}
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
      rightSidebar={
        !railOnly ? (
          <WorkspaceRightSidebar scope={navigation.scope} className="col-start-3 row-start-3" />
        ) : null
      }
    >
      <BottomBarModeContext.Provider
        value={{ ...navigation, terminalTitle: railOnly ? terminalTitle : null }}
      >
        {!status.visible && (
          <BottomBarOpenContext.Provider value={openTab}>
            <AgentDashboardHost>{null}</AgentDashboardHost>
          </BottomBarOpenContext.Provider>
        )}
        <WorkspaceTabPanels
          gridColumn={contentColumn}
          sidebarSide={side}
          railOnly={railOnly}
          layout={layout}
          away={away}
          renderTree={dockTree}
        />
      </BottomBarModeContext.Provider>
      <ContentBackdropLayer side={side} />
      {!navigation.terminalFocused && (
        <BottomBarModeContext.Provider value={navigation}>
          <HiddenFloatingTerminal statusVisible={status.visible} />
        </BottomBarModeContext.Provider>
      )}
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
