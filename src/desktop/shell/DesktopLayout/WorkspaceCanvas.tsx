import { useAuth } from "@/features/account";
import { useDirectorySync } from "@/features/spaces/messages";
import { HomeButton } from "./PersonalSidebar";
import { PaneSwapMode } from "./PaneSwapMode";
import { routes } from "@/shell";
import type { TabSide } from "@/shell/docking_layout";
import {
  dockLeaves,
  findDockLeaf,
  hydrateContentBackdrop,
  setBrowserWebviewsSuspended,
  startWorkspaceSides,
  useContentBackdrop,
  useWorkspaceStore,
  type WorkspaceView,
} from "@/features/app-windows";
import { allLayoutViews } from "@/features/app-windows";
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
import { useSpaceLanding } from "./use_space_landing";
import { useWorkspaceTabShortcuts } from "./use_workspace_tab_shortcuts";
import { disposeWorkspaceTab, workspaceTabsById } from "./workspace_view_lifecycle";
import { BackdropIdleOverlay, cn, Surface } from "@misty/ui";
import { SidebarAccountBar } from "./SidebarAccountBar";
import { SidebarNowPlaying } from "./SidebarNowPlaying";
import { SpaceRailNav } from "@/features/spaces";

const backdropMaxStrength = 0.4;
const backdropCurve = 1.5;
const backdropTimeKey = "misty.content-backdrop.time.v1";

function readSavedBackdropTime(name: string | null): number {
  try {
    const raw =
      typeof sessionStorage !== "undefined" ? sessionStorage.getItem(backdropTimeKey) : null;
    if (!raw) return 0;
    const parsed = JSON.parse(raw) as { name?: string | null; time?: number };
    if (parsed.name !== name) return 0;
    return typeof parsed.time === "number" && Number.isFinite(parsed.time) && parsed.time > 0
      ? parsed.time
      : 0;
  } catch {
    return 0;
  }
}

function saveBackdropTime(name: string | null, time: number) {
  try {
    if (typeof sessionStorage === "undefined" || !Number.isFinite(time) || time < 0) return;
    sessionStorage.setItem(backdropTimeKey, JSON.stringify({ name, time }));
  } catch {
    return;
  }
}

function configureBackdropVideo(video: HTMLVideoElement) {
  video.muted = true;
  video.defaultMuted = true;
  video.loop = true;
  video.playsInline = true;
  video.setAttribute("muted", "");
  video.setAttribute("playsinline", "");
  video.setAttribute("autoplay", "");
}

function playBackdropVideo(video: HTMLVideoElement, onBlocked?: () => void) {
  void video.play().catch((error: unknown) => {
    if ((error as Error | undefined)?.name === "NotAllowedError") {
      onBlocked?.();
    }
  });
}

function backdropFrameClass(side: TabSide) {
  return cn(
    "mt-[var(--pane-seam-top,0px)] mb-[var(--pane-seam-bottom,0px)]",
    side === "right"
      ? "ml-[var(--pane-seam-left,0px)] mr-[calc(var(--spacing)*14+1px)] rounded-tr-[var(--pane-radius,0.75rem)] rounded-tl-[var(--pane-corner-top-left,0px)] rounded-bl-[var(--pane-corner-bottom-left,0px)]"
      : "ml-[calc(var(--spacing)*14+1px)] mr-[var(--pane-seam-right,0px)] rounded-tl-[var(--pane-radius,0.75rem)] rounded-tr-[var(--pane-corner-top-right,0px)] rounded-br-[var(--pane-corner-bottom-right,0px)]",
  );
}

function ContentBackdropLayer({ side }: { side: TabSide }) {
  const url = useContentBackdrop((state) => state.url);
  const kind = useContentBackdrop((state) => state.kind);
  const name = useContentBackdrop((state) => state.name);
  const opacity = useContentBackdrop((state) => state.opacity);
  const idlePauseSeconds = useContentBackdrop((state) => state.idlePauseSeconds);
  const videoRef = useRef<HTMLVideoElement | null>(null);
  const canvasRef = useRef<HTMLCanvasElement | null>(null);
  const restoredForUrlRef = useRef<string | null>(null);
  const intentionallyPausedRef = useRef(false);
  const idleTimerRef = useRef<number | null>(null);
  const watchdogTimerRef = useRef<number | null>(null);
  const [idlePaused, setIdlePaused] = useState(false);
  const [videoPlaying, setVideoPlaying] = useState(false);
  const [hasFrozenFrame, setHasFrozenFrame] = useState(false);
  const activeVideo = Boolean(url && kind === "video" && opacity > 0);

  useEffect(() => {
    void hydrateContentBackdrop();
  }, []);

  const freezeFrame = useCallback(() => {
    const video = videoRef.current;
    const canvas = canvasRef.current;
    if (!video || !canvas || video.videoWidth <= 0 || video.videoHeight <= 0) return false;
    if (canvas.width !== video.videoWidth || canvas.height !== video.videoHeight) {
      canvas.width = video.videoWidth;
      canvas.height = video.videoHeight;
    }
    const ctx = canvas.getContext("2d");
    if (!ctx) return false;
    try {
      ctx.drawImage(video, 0, 0, canvas.width, canvas.height);
      setHasFrozenFrame(true);
      return true;
    } catch {
      return false;
    }
  }, []);

  const clearIdleTimer = useCallback(() => {
    if (idleTimerRef.current !== null) {
      window.clearTimeout(idleTimerRef.current);
      idleTimerRef.current = null;
    }
  }, []);

  const clearWatchdog = useCallback(() => {
    if (watchdogTimerRef.current !== null) {
      window.clearInterval(watchdogTimerRef.current);
      watchdogTimerRef.current = null;
    }
  }, []);

  const enterIdlePause = useCallback(() => {
    clearIdleTimer();
    clearWatchdog();
    const video = videoRef.current;
    if (video) {
      freezeFrame();
      if (video.readyState >= 1) saveBackdropTime(name, video.currentTime);
      intentionallyPausedRef.current = true;
      if (!video.paused) video.pause();
    } else {
      intentionallyPausedRef.current = true;
    }
    setVideoPlaying(false);
    setIdlePaused(true);
  }, [clearIdleTimer, clearWatchdog, freezeFrame, name]);

  const enterIdlePauseRef = useRef(enterIdlePause);
  enterIdlePauseRef.current = enterIdlePause;

  const resumeFromIdle = useCallback(() => {
    clearIdleTimer();
    intentionallyPausedRef.current = false;
    setIdlePaused(false);
    const video = videoRef.current;
    if (!video) return;
    configureBackdropVideo(video);
    if (video.ended) video.currentTime = 0;
    if (video.paused) playBackdropVideo(video, () => enterIdlePauseRef.current());
  }, [clearIdleTimer]);

  useEffect(() => {
    intentionallyPausedRef.current = false;
    clearIdleTimer();
    clearWatchdog();
    setIdlePaused(false);
    setVideoPlaying(false);
    setHasFrozenFrame(false);
  }, [clearIdleTimer, clearWatchdog, kind, url]);

  const attachVideoRef = useCallback((el: HTMLVideoElement | null) => {
    videoRef.current = el;
    if (!el) return;
    configureBackdropVideo(el);
    if (el.paused && !intentionallyPausedRef.current) {
      playBackdropVideo(el, () => enterIdlePauseRef.current());
    }
  }, []);

  useEffect(() => {
    if (!activeVideo || idlePaused) {
      clearWatchdog();
      return;
    }

    let lastTime = -1;
    let stuckTicks = 0;

    const watchdog = () => {
      if (intentionallyPausedRef.current) return;
      const video = videoRef.current;
      if (!video) return;
      if (video.paused || video.ended) {
        stuckTicks = 0;
        configureBackdropVideo(video);
        if (video.ended) video.currentTime = 0;
        playBackdropVideo(video, () => enterIdlePauseRef.current());
        return;
      }
      if (video.readyState >= 2) {
        if (video.currentTime === lastTime) {
          stuckTicks += 1;
          if (stuckTicks >= 2) {
            stuckTicks = 0;
            const duration = video.duration;
            video.currentTime =
              Number.isFinite(duration) && duration > 0 && video.currentTime + 0.05 < duration
                ? video.currentTime + 0.05
                : 0;
            playBackdropVideo(video, () => enterIdlePauseRef.current());
          }
        } else {
          lastTime = video.currentTime;
          stuckTicks = 0;
        }
      }
    };

    watchdogTimerRef.current = window.setInterval(watchdog, 5_000);
    return clearWatchdog;
  }, [activeVideo, clearWatchdog, idlePaused]);

  useEffect(() => {
    if (!activeVideo) {
      clearIdleTimer();
      return;
    }

    if (idlePauseSeconds === 0 && intentionallyPausedRef.current) {
      resumeFromIdle();
    }

    const ensurePlaying = () => {
      if (intentionallyPausedRef.current) return;
      const video = videoRef.current;
      if (!video) return;
      configureBackdropVideo(video);
      if (video.ended) video.currentTime = 0;
      if (video.paused) playBackdropVideo(video, () => enterIdlePauseRef.current());
    };

    const persistPosition = () => {
      const video = videoRef.current;
      if (video && video.readyState >= 1) saveBackdropTime(name, video.currentTime);
    };

    const scheduleIdlePause = () => {
      if (
        idlePauseSeconds <= 0 ||
        intentionallyPausedRef.current ||
        idleTimerRef.current !== null
      ) {
        return;
      }
      idleTimerRef.current = window.setTimeout(() => {
        idleTimerRef.current = null;
        enterIdlePause();
      }, idlePauseSeconds * 1_000);
    };

    const onVisibilityChange = () => {
      if (document.hidden) {
        scheduleIdlePause();
      } else if (!intentionallyPausedRef.current) {
        clearIdleTimer();
        ensurePlaying();
      }
    };

    const onBlur = () => {
      scheduleIdlePause();
    };

    const onFocusOrShow = () => {
      if (intentionallyPausedRef.current) return;
      clearIdleTimer();
      ensurePlaying();
    };

    const onPointerDown = () => {
      if (intentionallyPausedRef.current) return;
      clearIdleTimer();
      ensurePlaying();
    };

    const onKeyDown = (event: KeyboardEvent) => {
      if (intentionallyPausedRef.current) {
        event.preventDefault();
        event.stopPropagation();
        resumeFromIdle();
        return;
      }
      clearIdleTimer();
      ensurePlaying();
    };

    if (!intentionallyPausedRef.current) {
      ensurePlaying();
      if (document.hidden || !document.hasFocus()) scheduleIdlePause();
    }

    document.addEventListener("visibilitychange", onVisibilityChange);
    window.addEventListener("blur", onBlur);
    window.addEventListener("focus", onFocusOrShow);
    window.addEventListener("pageshow", onFocusOrShow);
    window.addEventListener("pagehide", persistPosition);
    window.addEventListener("beforeunload", persistPosition);
    window.addEventListener("pointerdown", onPointerDown, { capture: true });
    window.addEventListener("keydown", onKeyDown, { capture: true });
    return () => {
      persistPosition();
      clearIdleTimer();
      document.removeEventListener("visibilitychange", onVisibilityChange);
      window.removeEventListener("blur", onBlur);
      window.removeEventListener("focus", onFocusOrShow);
      window.removeEventListener("pageshow", onFocusOrShow);
      window.removeEventListener("pagehide", persistPosition);
      window.removeEventListener("beforeunload", persistPosition);
      window.removeEventListener("pointerdown", onPointerDown, { capture: true });
      window.removeEventListener("keydown", onKeyDown, { capture: true });
    };
  }, [activeVideo, clearIdleTimer, enterIdlePause, idlePauseSeconds, name, resumeFromIdle, url]);

  useEffect(() => {
    setBrowserWebviewsSuspended(activeVideo && idlePaused, "backdrop-screensaver");
    return () => setBrowserWebviewsSuspended(false, "backdrop-screensaver");
  }, [activeVideo, idlePaused]);

  if (!url || !kind || opacity <= 0) return null;
  const strength = backdropMaxStrength * opacity ** backdropCurve;
  const frameClass = backdropFrameClass(side);

  return (
    <>
      <div
        aria-hidden="true"
        data-content-backdrop=""
        style={{ gridColumn: "1 / -1", gridRow: 3 }}
        className={cn("pointer-events-none relative z-0 overflow-hidden", frameClass)}
      >
        {kind === "video" ? (
          <>
            <video
              ref={attachVideoRef}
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
              onLoadedMetadata={(event) => {
                const el = event.currentTarget;
                configureBackdropVideo(el);
                if (restoredForUrlRef.current !== url) {
                  restoredForUrlRef.current = url;
                  const saved = readSavedBackdropTime(name);
                  if (saved > 0 && Number.isFinite(el.duration) && saved < el.duration) {
                    el.currentTime = saved;
                  }
                }
                if (!intentionallyPausedRef.current) {
                  playBackdropVideo(el, () => enterIdlePauseRef.current());
                }
              }}
              onLoadedData={(event) => {
                const el = event.currentTarget;
                configureBackdropVideo(el);
                freezeFrame();
                if (!intentionallyPausedRef.current) {
                  playBackdropVideo(el, () => enterIdlePauseRef.current());
                }
              }}
              onCanPlay={(event) => {
                const el = event.currentTarget;
                configureBackdropVideo(el);
                if (!hasFrozenFrame) freezeFrame();
                if (el.paused && !intentionallyPausedRef.current) {
                  playBackdropVideo(el, () => enterIdlePauseRef.current());
                }
              }}
              onCanPlayThrough={(event) => {
                const el = event.currentTarget;
                configureBackdropVideo(el);
                if (el.paused && !intentionallyPausedRef.current) {
                  playBackdropVideo(el, () => enterIdlePauseRef.current());
                }
              }}
              onPlaying={() => {
                if (!intentionallyPausedRef.current) setVideoPlaying(true);
              }}
              onPause={(event) => {
                setVideoPlaying(false);
                if (intentionallyPausedRef.current) return;
                const el = event.currentTarget;
                freezeFrame();
                configureBackdropVideo(el);
                playBackdropVideo(el, () => enterIdlePauseRef.current());
              }}
              onStalled={(event) => {
                if (intentionallyPausedRef.current) return;
                const el = event.currentTarget;
                configureBackdropVideo(el);
                if (el.paused) playBackdropVideo(el, () => enterIdlePauseRef.current());
              }}
              onEnded={(event) => {
                if (intentionallyPausedRef.current) return;
                const el = event.currentTarget;
                el.currentTime = 0;
                playBackdropVideo(el, () => enterIdlePauseRef.current());
              }}
              style={{ opacity: videoPlaying && !idlePaused ? 1 : 0 }}
              className="h-full w-full rounded-[inherit] object-cover"
            />
            <canvas
              ref={canvasRef}
              aria-hidden="true"
              style={{ opacity: hasFrozenFrame && (!videoPlaying || idlePaused) ? 1 : 0 }}
              className="pointer-events-none absolute inset-0 h-full w-full rounded-[inherit] object-cover"
            />
          </>
        ) : (
          <img src={url} alt="" className="h-full w-full rounded-[inherit] object-cover" />
        )}
        <Surface
          tone="workspace"
          aria-hidden="true"
          className="pointer-events-none absolute inset-0 rounded-[inherit]"
          style={{ opacity: 1 - strength }}
        />
      </div>
      {activeVideo ? <BackdropIdleOverlay open={idlePaused} onResume={resumeFromIdle} /> : null}
    </>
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

  const { user } = useAuth();
  useDirectorySync(user?.id ?? "");
  const windowSpace = useWindowSpace();
  useSpaceLanding(windowSpace?.id, openTab, Boolean(windowSpace?.is_personal), Boolean(user));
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
  const hasContentBackdrop = useContentBackdrop((state) => Boolean(state.url && state.opacity > 0));

  return (
    <>
      <Surface
        tone="chrome"
        className={`grid h-full min-h-0 min-w-0 grid-rows-[auto_auto_minmax(0,1fr)_auto] overflow-clip ${
          side === "right" ? "grid-cols-[minmax(0,1fr)_auto]" : "grid-cols-[auto_minmax(0,1fr)]"
        }`}
        data-workspace-panes={leaves.length}
        data-workspace-backdrop={hasContentBackdrop ? "true" : undefined}
      >
        <SidebarDrawer
          side={side}
          gridColumn={sidebarColumn}
          rail={
            <SpaceRailNav
              start={<HomeButton side={side} onOpen={openTab} />}
              side={side}
              onOpen={openTab}
            />
          }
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
