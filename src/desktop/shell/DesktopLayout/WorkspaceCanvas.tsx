import { PaneSwapMode } from "./PaneSwapMode";
import { routes } from "@/shell";
import type { TabSide } from "@/shell/docking_layout";
import {
  dockLeaves,
  findDockLeaf,
  hydrateContentBackdrop,
  startWorkspaceSides,
  useContentBackdrop,
  useWorkspaceStore,
  type WorkspaceView,
} from "@/features/app-windows";
import { allLayoutViews } from "@/features/app-windows";
import type { DockSplitDirection } from "@/features/app-windows";
import { useCallback, useEffect, useMemo, useRef, type ReactNode } from "react";
import { useLocation, useNavigate } from "react-router-dom";
import { WorkspaceDockTree } from "./WorkspaceDockTree";
import { SidebarDrawer } from "./SidebarDrawer";
import { WorkspaceSidebar } from "./WorkspaceSidebar";
import { useClearTabsShortcut } from "./UseClearTabsShortcut";
import { AppBadgeSync } from "./attention";
import { WorkspaceTabPanels } from "./WorkspaceTabPanels";
import { TopEdge } from "./TopEdge";
import { WorkspaceTabBar } from "./WorkspaceTabBar";
import { WorkspaceSearch } from "./search/WorkspaceSearch";
import { openWorkspaceRoute, openWorkspaceRouteIn } from "./space_navigation";
import { AgentSettingsDialog, openAgentThread, TrayAgentsSync } from "@/features/agents";
import { openRouteEvent } from "@/shared/lib/open_route";
import {
  useCanvasTools,
  useMistyDomainTools,
  useWhiteboardTools,
  useWindowSpace,
} from "@/features/spaces";
import type { WorkspaceTab } from "@/features/app-windows";
import { useWorkspaceCanvasShortcuts } from "./use_workspace_canvas_shortcuts";
import { useWorkspaceTabShortcuts } from "./use_workspace_tab_shortcuts";
import { disposeWorkspaceTab, workspaceTabsById } from "./workspace_view_lifecycle";
import { cn, Surface } from "@misty/ui";
import { SidebarAccountBar } from "./SidebarAccountBar";
import { SidebarNowPlaying } from "./SidebarNowPlaying";
import { SpaceRailNav } from "@/features/spaces";

function ContentBackdropLayer({ side }: { side: TabSide }) {
  const url = useContentBackdrop((state) => state.url);
  const kind = useContentBackdrop((state) => state.kind);
  const opacity = useContentBackdrop((state) => state.opacity);
  const videoRef = useRef<HTMLVideoElement | null>(null);

  useEffect(() => {
    void hydrateContentBackdrop();
  }, []);

  useEffect(() => {
    if (kind !== "video" || !url) return;
    const ensurePlaying = () => {
      const video = videoRef.current;
      if (!video || document.hidden) return;
      video.muted = true;
      video.defaultMuted = true;
      video.loop = true;
      video.playsInline = true;
      if (video.paused) void video.play().catch(() => undefined);
    };
    ensurePlaying();
    document.addEventListener("visibilitychange", ensurePlaying);
    window.addEventListener("focus", ensurePlaying);
    window.addEventListener("pointerdown", ensurePlaying, { capture: true });
    window.addEventListener("keydown", ensurePlaying, { capture: true });
    return () => {
      document.removeEventListener("visibilitychange", ensurePlaying);
      window.removeEventListener("focus", ensurePlaying);
      window.removeEventListener("pointerdown", ensurePlaying, { capture: true });
      window.removeEventListener("keydown", ensurePlaying, { capture: true });
    };
  }, [kind, url]);

  if (!url || !kind || opacity <= 0) return null;

  return (
    <div
      aria-hidden="true"
      data-content-backdrop=""
      style={{ gridColumn: "1 / -1", gridRow: 3 }}
      className={cn(
        "pointer-events-none relative z-[var(--stack-overlay-raised)] overflow-hidden mix-blend-screen [html[data-theme='light']_&]:mix-blend-multiply",
        "mt-[var(--pane-seam-top,0px)] mb-[var(--pane-seam-bottom,0px)]",
        side === "right"
          ? "ml-[var(--pane-seam-left,0px)] mr-[calc(var(--spacing)*14+1px)] rounded-tr-[var(--pane-radius,0.75rem)] rounded-tl-[var(--pane-corner-top-left,0px)] rounded-bl-[var(--pane-corner-bottom-left,0px)]"
          : "ml-[calc(var(--spacing)*14+1px)] mr-[var(--pane-seam-right,0px)] rounded-tl-[var(--pane-radius,0.75rem)] rounded-tr-[var(--pane-corner-top-right,0px)] rounded-br-[var(--pane-corner-bottom-right,0px)]",
      )}
    >
      {kind === "video" ? (
        <video
          ref={videoRef}
          key={url}
          src={url}
          autoPlay
          loop
          muted
          playsInline
          controls={false}
          disablePictureInPicture
          disableRemotePlayback
          preload="auto"
          onLoadedData={(event) => {
            const el = event.currentTarget;
            el.muted = true;
            void el.play().catch(() => undefined);
          }}
          onCanPlay={(event) => {
            const el = event.currentTarget;
            el.muted = true;
            if (el.paused) void el.play().catch(() => undefined);
          }}
          onEnded={(event) => {
            const el = event.currentTarget;
            el.currentTime = 0;
            void el.play().catch(() => undefined);
          }}
          style={{ opacity }}
          className="h-full w-full rounded-[inherit] object-cover"
        />
      ) : (
        <img
          src={url}
          alt=""
          style={{ opacity }}
          className="h-full w-full rounded-[inherit] object-cover"
        />
      )}
    </div>
  );
}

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
  useEffect(() => {
    if (followedSavedPages.current) return;
    followedSavedPages.current = true;
    if (allLayoutViews(useWorkspaceStore.getState().layout).length) navigateToActiveLayoutTab();
  }, [navigateToActiveLayoutTab]);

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

  const windowSpace = useWindowSpace();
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

  return (
    <>
      <Surface
        tone="chrome"
        className={`grid h-full min-h-0 min-w-0 grid-rows-[auto_auto_minmax(0,1fr)_auto] overflow-clip ${
          side === "right" ? "grid-cols-[minmax(0,1fr)_auto]" : "grid-cols-[auto_minmax(0,1fr)]"
        }`}
        data-workspace-panes={leaves.length}
      >
        <SidebarDrawer
          side={side}
          gridColumn={sidebarColumn}
          rail={<SpaceRailNav side={side} onOpen={openTab} />}
          footer={
            props.stripAccount ? (
              <SidebarAccountBar
                side={side}
                above={
                  <>
                    <SidebarNowPlaying onOpen={openTab} />
                    {props.stripCall}
                  </>
                }
              >
                {props.stripAccount}
              </SidebarAccountBar>
            ) : null
          }
        >
          <WorkspaceSidebar position={side} hasRail onOpen={openTab} />
        </SidebarDrawer>
        <TopEdge gridColumn={contentColumn} side={side} />
        <WorkspaceTabBar
          gridColumn="1 / -1"
          side={side}
          captionSlot={props.windowsTitlebarControls}
          onOpen={openTab}
          onClosed={navigateToActiveLayoutTab}
        />
        <WorkspaceTabPanels
          gridColumn={contentColumn}
          sidebarSide={side}
          layout={layout}
          away={away}
          renderTree={dockTree}
        />
        <ContentBackdropLayer side={side} />
        <PaneSwapMode />
        <WorkspaceSearch onOpen={openTab} path={location.pathname} />
        <AppBadgeSync />
        <TrayAgentsSync
          onOpenChat={(agentId, chatId) =>
            openAgentThread(agentId, chatId, (route) => openWorkspaceRoute(route, openTab))
          }
        />
        <AgentSettingsDialog />
      </Surface>
    </>
  );
}
