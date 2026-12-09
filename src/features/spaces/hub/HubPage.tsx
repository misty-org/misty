import { listen } from "@tauri-apps/api/event";
import {
  ArrowLeft,
  ArrowUp,
  ArrowUpRight,
  Brain,
  FileText,
  Globe,
  GripHorizontal,
  GripVertical,
  Plug,
  Presentation,
  Sparkles,
  Table,
  X,
} from "lucide-react";
import {
  useCallback,
  useEffect,
  useMemo,
  useRef,
  useState,
  type PointerEvent as ReactPointerEvent,
  type ReactNode,
} from "react";
import {
  EmptyState,
  ErrorState,
  FramedBar,
  FramedPage,
  IconButton,
  OverflowFadeText,
  PaneLoading,
  SplitHandle,
  SplitPane,
  SplitPanes,
  Text,
  ThreadRow,
  ToolSuspense,
  cn,
  lazyTool,
} from "@misty/ui";
import { useContentBackdrop } from "@/features/app-windows";
import { useRemoteDevicesStore } from "@/features/account";
import { spaceCoreEvent } from "@/features/spaces/list/apply_realtime_event";
import { spacesAPI } from "@/features/spaces/api/api";
import type { SpaceConversation, SpaceEvent } from "@/features/spaces/api/dto/entities";
import { tasksAPI } from "@/features/spaces/tasks/tasks_api";
import type { SpaceProject } from "@/features/spaces/tasks/task_types";
import { shortRepoName } from "@/features/spaces/tasks/project_repository_store";
import { requestOpenRoute } from "@/shared/lib/open_route";
import { hasTauriInternals } from "@/shared/platform/tauri";
import {
  AgentAvatar,
  ConnectedAppsSection,
  TERMINAL_CLOSED_EVENT,
  TERMINAL_STATE_EVENT,
  terminalAPI,
  usePersonalAgentsStore,
  type KeptTerminal,
} from "@/features/agents";
import {
  hubAPI,
  type SpaceHub,
  type SpaceHubMemory,
  type SpaceHubPatch,
} from "./hub_api";
import { syncHubAgent } from "./hub_channel";
import { spriteByShape } from "./hub_sprites";
import { HubComputers } from "./HubComputers";
import { HubControlBar, PANE_ICONS } from "./HubControlBar";
import { HubMemorySection } from "./HubMemorySection";
import { HubSkillsSection } from "./HubSkillsSection";
import { HubTerminalPane } from "./HubTerminalPane";
import {
  finishedToday,
  isWaiting,
  runningThreads,
  useHubThreads,
  type HubThreadRow,
} from "./hub_live";
import {
  ADDABLE_PANES,
  PANE_SHORTCUT_KEYS,
  TILE_TITLES,
  defaultWorkspaceState,
  readWorkspaces,
  saveWorkspaces,
  type HubPaneItem,
  type HubWorkspaceState,
  type TileId,
} from "./hub_workspaces";

const HubThread = lazyTool(() => import("./HubThread"));

type HubView = "dashboard" | TileId;

function threadRoute(spaceId: string, thread: HubThreadRow): string {
  return `/spaces/${encodeURIComponent(spaceId)}/channels/${encodeURIComponent(thread.conversation_id)}/threads/${encodeURIComponent(thread.id)}`;
}

function channelRoute(spaceId: string, channelId: string): string {
  return `/spaces/${encodeURIComponent(spaceId)}/channels/${encodeURIComponent(channelId)}`;
}

function SkillIcon({ id }: { id: string }) {
  const key = id.toLowerCase();
  if (key.includes("doc")) return <FileText className="h-4 w-4 shrink-0 text-ink-muted" />;
  if (key.includes("sheet")) return <Table className="h-4 w-4 shrink-0 text-ink-muted" />;
  if (key.includes("slide")) return <Presentation className="h-4 w-4 shrink-0 text-ink-muted" />;
  if (key.includes("research") || key.includes("web"))
    return <Globe className="h-4 w-4 shrink-0 text-ink-muted" />;
  return <Sparkles className="h-4 w-4 shrink-0 text-ink-muted" />;
}

function formatSkillLabel(id: string): string {
  const clean = id.replace(/[_-]+/g, " ").trim();
  return clean ? clean.charAt(0).toUpperCase() + clean.slice(1) : id;
}

export function HubPage({ spaceId }: { spaceId: string }) {
  const [hub, setHub] = useState<SpaceHub | null>(null);
  const [conversations, setConversations] = useState<SpaceConversation[]>([]);
  const [projects, setProjects] = useState<SpaceProject[]>([]);
  const [memories, setMemories] = useState<SpaceHubMemory[]>([]);
  const [terminals, setTerminals] = useState<KeptTerminal[]>([]);
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState<string | null>(null);
  const [view, setView] = useState<HubView>("dashboard");
  const [askDraft, setAskDraft] = useState("");
  const [wsState, setWsState] = useState<HubWorkspaceState>(() => readWorkspaces(spaceId));
  const [focusedKey, setFocusedKey] = useState<string>("");
  const [draggingKey, setDraggingKey] = useState<string | null>(null);
  const [dropTargetKey, setDropTargetKey] = useState<string | null>(null);
  const suppressClickRef = useRef(false);
  const dragGhostRef = useRef<HTMLDivElement | null>(null);
  const dragPosRef = useRef({ x: 0, y: 0 });
  const [isDesktop, setIsDesktop] = useState(() =>
    typeof window !== "undefined" ? window.matchMedia("(min-width: 768px)").matches : true,
  );
  const hasBackdrop = useContentBackdrop((state) => Boolean(state.url && state.opacity > 0));
  const { threads } = useHubThreads(spaceId);
  const personalAgents = usePersonalAgentsStore((state) => state.agents);

  const activeWorkspace = useMemo(
    () => wsState.workspaces.find((ws) => ws.id === wsState.activeId) ?? wsState.workspaces[0]!,
    [wsState],
  );

  const commitWorkspaces = useCallback(
    (updater: (prev: HubWorkspaceState) => HubWorkspaceState) => {
      setWsState((prev) => {
        const next = updater(prev);
        saveWorkspaces(spaceId, next);
        return next;
      });
    },
    [spaceId],
  );

  const refreshTerminals = useCallback(async () => {
    try {
      const list = await terminalAPI.list();
      setTerminals(list);
    } catch {
      setTerminals([]);
    }
  }, []);

  useEffect(() => {
    void refreshTerminals();
    void useRemoteDevicesStore
      .getState()
      .load()
      .catch(() => undefined);
    if (!hasTauriInternals()) return;
    let active = true;
    let refreshTimer: number | undefined;
    const scheduleRefresh = () => {
      if (!active || refreshTimer !== undefined) return;
      refreshTimer = window.setTimeout(() => {
        refreshTimer = undefined;
        if (active) void refreshTerminals();
      }, 250);
    };
    const unsubs: Array<() => void> = [];
    void Promise.all([
      listen(TERMINAL_STATE_EVENT, scheduleRefresh),
      listen(TERMINAL_CLOSED_EVENT, scheduleRefresh),
    ]).then((fns) => {
      if (!active) {
        fns.forEach((fn) => fn());
        return;
      }
      unsubs.push(...fns);
    });
    return () => {
      active = false;
      if (refreshTimer !== undefined) window.clearTimeout(refreshTimer);
      unsubs.forEach((fn) => fn());
    };
  }, [refreshTerminals]);

  useEffect(() => {
    const mq = window.matchMedia("(min-width: 768px)");
    const onChange = () => setIsDesktop(mq.matches);
    onChange();
    mq.addEventListener("change", onChange);
    return () => mq.removeEventListener("change", onChange);
  }, []);

  useEffect(() => {
    setWsState(readWorkspaces(spaceId));
  }, [spaceId]);

  useEffect(() => {
    if (view === "dashboard") return;
    const onKeyDown = (event: KeyboardEvent) => {
      if (event.key === "Escape") {
        const tag = (event.target as HTMLElement | null)?.tagName;
        if (tag === "INPUT" || tag === "TEXTAREA") return;
        setView("dashboard");
      }
    };
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, [view]);

  const swapPanes = useCallback(
    (fromKey: string, toKey: string) => {
      if (fromKey === toKey) return;
      commitWorkspaces((prev) => ({
        ...prev,
        workspaces: prev.workspaces.map((ws) => {
          if (ws.id !== prev.activeId) return ws;
          const a = ws.panes.findIndex((p) => p.key === fromKey);
          const b = ws.panes.findIndex((p) => p.key === toKey);
          if (a < 0 || b < 0) return ws;
          const panes = [...ws.panes];
          const tmp = panes[a]!;
          panes[a] = panes[b]!;
          panes[b] = tmp;
          return { ...ws, panes };
        }),
      }));
    },
    [commitWorkspaces],
  );

  const addPane = useCallback(
    (kind: TileId, extra?: { terminalId?: string; folder?: string }) => {
      const key = `p-${kind}-${crypto.randomUUID().slice(0, 8)}`;
      commitWorkspaces((prev) => ({
        ...prev,
        workspaces: prev.workspaces.map((ws) =>
          ws.id === prev.activeId
            ? { ...ws, panes: [...ws.panes, { key, kind, ...extra }] }
            : ws,
        ),
      }));
      setFocusedKey(key);
      setView("dashboard");
    },
    [commitWorkspaces],
  );

  const removePane = useCallback(
    (key: string) => {
      commitWorkspaces((prev) => ({
        ...prev,
        workspaces: prev.workspaces.map((ws) => {
          if (ws.id !== prev.activeId || ws.panes.length <= 1) return ws;
          return { ...ws, panes: ws.panes.filter((p) => p.key !== key) };
        }),
      }));
    },
    [commitWorkspaces],
  );

  const selectWorkspace = useCallback(
    (id: string) => {
      commitWorkspaces((prev) => ({ ...prev, activeId: id }));
      setView("dashboard");
    },
    [commitWorkspaces],
  );

  const createWorkspace = useCallback(() => {
    commitWorkspaces((prev) => {
      const nextNum = prev.workspaces.length + 1;
      const id = `ws-${crypto.randomUUID().slice(0, 8)}`;
      return {
        activeId: id,
        workspaces: [
          ...prev.workspaces,
          {
            id,
            name: `Workspace ${nextNum}`,
            panes: [
              { key: `p-orchestrator-${id}`, kind: "orchestrator" },
              { key: `p-projects-${id}`, kind: "projects" },
            ],
          },
        ],
      };
    });
    setView("dashboard");
  }, [commitWorkspaces]);

  const renameWorkspace = useCallback(
    (id: string, nextName: string) => {
      const cleaned = nextName.trim();
      if (!cleaned) return;
      commitWorkspaces((prev) => ({
        ...prev,
        workspaces: prev.workspaces.map((ws) => (ws.id === id ? { ...ws, name: cleaned } : ws)),
      }));
    },
    [commitWorkspaces],
  );

  const deleteWorkspace = useCallback(
    (id: string) => {
      commitWorkspaces((prev) => {
        if (prev.workspaces.length <= 1) return prev;
        const remaining = prev.workspaces.filter((ws) => ws.id !== id);
        return {
          activeId: prev.activeId === id ? remaining[0]!.id : prev.activeId,
          workspaces: remaining,
        };
      });
      setView("dashboard");
    },
    [commitWorkspaces],
  );

  const resetWorkspace = useCallback(() => {
    const fresh = defaultWorkspaceState().workspaces[0]!;
    commitWorkspaces((prev) => ({
      ...prev,
      workspaces: prev.workspaces.map((ws) =>
        ws.id === prev.activeId ? { ...ws, panes: fresh.panes } : ws,
      ),
    }));
  }, [commitWorkspaces]);

  useEffect(() => {
    if (view !== "dashboard") return;
    const onKeyDown = (event: KeyboardEvent) => {
      if (!event.altKey || event.metaKey || event.ctrlKey || event.shiftKey) return;
      const tag = (event.target as HTMLElement | null)?.tagName;
      if (tag === "INPUT" || tag === "TEXTAREA" || (event.target as HTMLElement | null)?.closest(".xterm")) {
        return;
      }
      const digit = event.code.startsWith("Digit") ? event.code.slice(5) : event.key;
      const match = ADDABLE_PANES.find((kind) => PANE_SHORTCUT_KEYS[kind] === digit);
      if (!match) return;
      event.preventDefault();
      addPane(match);
    };
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, [view, addPane]);

  const attachTerminal = useCallback(
    (term: KeptTerminal) => {
      const existing = activeWorkspace.panes.find(
        (p) => p.kind === "terminal" && p.terminalId === term.id,
      );
      if (existing) {
        setFocusedKey(existing.key);
        setView("dashboard");
        return;
      }
      addPane("terminal", { terminalId: term.id, folder: term.folder });
    },
    [activeWorkspace.panes, addPane],
  );

  const startPaneDrag = useCallback(
    (paneKey: string, event: ReactPointerEvent<HTMLElement>) => {
      if (event.button !== 0) return;
      const target = event.target as HTMLElement | null;
      if (target?.closest("input, textarea, button, a, [contenteditable], .xterm")) return;
      const startX = event.clientX;
      const startY = event.clientY;
      let started = false;
      let hovered: string | null = null;
      let rafId = 0;
      let lastX = startX;
      let lastY = startY;

      const paneAt = (x: number, y: number): string | null => {
        const elements = document.elementsFromPoint(x, y);
        for (const el of elements) {
          const tile = (el as HTMLElement).closest?.("[data-hub-pane]") as HTMLElement | null;
          const key = tile?.dataset.hubPane;
          if (key) return key;
        }
        return null;
      };

      const cleanup = () => {
        if (rafId) cancelAnimationFrame(rafId);
        window.removeEventListener("pointermove", onMove);
        window.removeEventListener("pointerup", onUp);
        window.removeEventListener("pointercancel", onCancel);
        document.body.style.userSelect = "";
        document.body.style.cursor = "";
        setDraggingKey(null);
        setDropTargetKey(null);
      };

      const onMove = (moveEvent: PointerEvent) => {
        lastX = moveEvent.clientX;
        lastY = moveEvent.clientY;
        if (!started) {
          if (Math.hypot(lastX - startX, lastY - startY) < 6) return;
          started = true;
          dragPosRef.current = { x: lastX, y: lastY };
          setDraggingKey(paneKey);
          document.body.style.userSelect = "none";
          document.body.style.cursor = "grabbing";
        }
        dragPosRef.current = { x: lastX, y: lastY };
        if (dragGhostRef.current) {
          dragGhostRef.current.style.transform = `translate3d(${lastX - 24}px, ${lastY - 20}px, 0)`;
        }
        if (!rafId) {
          rafId = requestAnimationFrame(() => {
            rafId = 0;
            const over = paneAt(lastX, lastY);
            const nextHovered = over && over !== paneKey ? over : null;
            if (nextHovered !== hovered) {
              hovered = nextHovered;
              setDropTargetKey(nextHovered);
            }
          });
        }
      };

      const onUp = (upEvent: PointerEvent) => {
        const finalTarget = started
          ? (paneAt(upEvent.clientX, upEvent.clientY) ?? hovered)
          : null;
        cleanup();
        if (started) {
          suppressClickRef.current = true;
          setTimeout(() => {
            suppressClickRef.current = false;
          }, 0);
          if (finalTarget && finalTarget !== paneKey) swapPanes(paneKey, finalTarget);
        }
      };

      const onCancel = () => cleanup();

      window.addEventListener("pointermove", onMove);
      window.addEventListener("pointerup", onUp);
      window.addEventListener("pointercancel", onCancel);
    },
    [swapPanes],
  );

  const loadAll = useCallback(async () => {
    setLoading(true);
    setError(null);
    try {
      const [hubData, convRes, memRes, projRes] = await Promise.all([
        hubAPI.get(spaceId),
        spacesAPI.conversations(spaceId),
        hubAPI.listMemories(spaceId).catch(() => ({ memories: [] })),
        tasksAPI.projects(spaceId).catch(() => ({ projects: [] })),
      ]);
      setHub(hubData);
      setConversations(convRes.conversations ?? []);
      setMemories(memRes.memories ?? []);
      setProjects((projRes.projects ?? []).filter((p) => !p.archived_at));
    } catch (err) {
      setError(err instanceof Error ? err.message : "Could not load Hub");
    } finally {
      setLoading(false);
    }
  }, [spaceId]);

  const refreshConversations = useCallback(async () => {
    try {
      const convRes = await spacesAPI.conversations(spaceId);
      setConversations(convRes.conversations ?? []);
    } catch {
      return;
    }
  }, [spaceId]);

  const refreshMemories = useCallback(async () => {
    try {
      const memRes = await hubAPI.listMemories(spaceId);
      setMemories(memRes.memories ?? []);
    } catch {
      return;
    }
  }, [spaceId]);

  const refreshHub = useCallback(async () => {
    try {
      const next = await hubAPI.get(spaceId);
      setHub(next);
    } catch {
      return;
    }
  }, [spaceId]);

  const saveHub = useCallback(
    async (patch: SpaceHubPatch) => {
      const next = await hubAPI.update(spaceId, patch);
      setHub(next);
    },
    [spaceId],
  );

  useEffect(() => {
    void loadAll();
  }, [loadAll]);

  useEffect(() => {
    const ofThisSpace = (event: Event) => {
      const detail = (event as CustomEvent<SpaceEvent>).detail;
      return detail?.space_id === spaceId ? detail : null;
    };
    const onHubEvent = (event: Event) => {
      const detail = ofThisSpace(event);
      if (!detail) return;
      if (detail.type === "orchestrator.updated") void refreshHub();
      if (detail.type === "core.memory.created" || detail.type === "core.memory.deleted")
        void refreshMemories();
    };
    const onConversation = (event: Event) => {
      const detail = ofThisSpace(event);
      if (detail?.type === "conversation.created" || detail?.type === "conversation.updated")
        void refreshConversations();
    };
    window.addEventListener(spaceCoreEvent, onHubEvent);
    window.addEventListener("misty:space-conversation-event", onConversation);
    return () => {
      window.removeEventListener(spaceCoreEvent, onHubEvent);
      window.removeEventListener("misty:space-conversation-event", onConversation);
    };
  }, [spaceId, refreshHub, refreshMemories, refreshConversations]);

  useEffect(() => {
    if (hub) void syncHubAgent(spaceId, hub).catch(() => undefined);
  }, [spaceId, hub, memories]);

  const agentChannels = useMemo(
    () =>
      conversations.filter(
        (conv) => conv.kind === "agent" && conv.id !== hub?.conversation_id,
      ),
    [conversations, hub?.conversation_id],
  );

  const allThreads = useMemo(() => threads ?? [], [threads]);
  const hubChannelId = hub?.conversation_id ?? "";
  const liveThreads = useMemo(
    () => runningThreads(allThreads, hubChannelId),
    [allThreads, hubChannelId],
  );
  const needsYouThreads = useMemo(
    () => liveThreads.filter((thread) => isWaiting(thread) || thread.can_approve),
    [liveThreads],
  );
  const recentThreads = useMemo(
    () => finishedToday(allThreads, hubChannelId),
    [allThreads, hubChannelId],
  );
  const skills = hub?.skills ?? [];

  const agentOf = (agentId: string | null | undefined) =>
    agentId ? personalAgents.find((item) => item.id === agentId) : undefined;

  if (loading && !hub) {
    return <PaneLoading label="Loading Hub" />;
  }

  if (error || !hub) {
    return (
      <ErrorState
        title="Hub could not be loaded"
        line={error ?? undefined}
        action={{ label: "Try again", onClick: () => void loadAll() }}
      />
    );
  }

  const paneTitle = (pane: HubPaneItem): string =>
    pane.kind === "orchestrator" ? hub.name || "Orchestrator" : TILE_TITLES[pane.kind];

  const subpageTitle: Record<TileId, string> = {
    terminal: "Terminal",
    orchestrator: hub.name || "Orchestrator",
    projects: "Projects",
    devices: "Devices",
    needs_you: "Inbox",
    agents: "Agents",
    recent: "Recent",
    connectors: "Connectors",
    skills: "Skills",
    memory: "Memory",
  };

  const openThread = (thread: HubThreadRow) => {
    requestOpenRoute(threadRoute(spaceId, thread));
  };

  const openChannel = (channel: SpaceConversation) => {
    requestOpenRoute(channelRoute(spaceId, channel.id));
  };

  const submitAsk = () => {
    if (!askDraft.trim()) return;
    setAskDraft("");
    setView("orchestrator");
  };

  const hubSprite = spriteByShape[hub.appearance?.shape ?? "cloud"];
  const panes = activeWorkspace.panes;
  const focusedPane = panes.find((p) => p.key === focusedKey) ?? panes[0];
  const focusedLabel = focusedPane ? paneTitle(focusedPane).toLowerCase() : "hub";

  const renderPaneBody = (pane: HubPaneItem): ReactNode => {
    switch (pane.kind) {
      case "terminal":
        return (
          <HubTerminalPane
            paneKey={pane.key}
            conversationId={hub.conversation_id}
            initialTerminalId={pane.terminalId}
            initialFolder={pane.folder}
            terminals={terminals}
            onTerminalsChanged={() => void refreshTerminals()}
            onClosePane={panes.length > 1 ? () => removePane(pane.key) : undefined}
          />
        );
      case "devices":
        return <HubComputers spaceId={spaceId} channels={agentChannels} threads={allThreads} />;
      case "orchestrator":
        return (
          <div className="flex h-full min-h-0 flex-col justify-between gap-3">
            <div className="flex items-start gap-3">
              <img
                src={hubSprite}
                alt=""
                aria-hidden="true"
                className="h-9 w-9 shrink-0 object-contain"
              />
              <div className="min-w-0 flex-1">
                <Text as="p" bare size="control" tone="bright" className="truncate font-medium">
                  {hub.name || "Orchestrator"}
                </Text>
                <Text as="p" bare size="meta" tone="muted" className="mt-0.5 line-clamp-2">
                  {liveThreads.length > 0
                    ? `${liveThreads.length} active run${liveThreads.length === 1 ? "" : "s"} in this Space.`
                    : "Ready to coordinate your agents, devices, and workspace."}
                </Text>
              </div>
            </div>
            <form
              onClick={(event) => event.stopPropagation()}
              onSubmit={(event) => {
                event.preventDefault();
                submitAsk();
              }}
              className="flex items-center gap-2 rounded-md border border-charcoal-border bg-charcoal-bg py-1.5 pr-1.5 pl-3 transition-colors focus-within:border-charcoal-border-strong"
            >
              <input
                type="text"
                value={askDraft}
                onChange={(event) => setAskDraft(event.target.value)}
                placeholder={`Ask ${hub.name || "Orchestrator"}…`}
                aria-label="Ask Orchestrator"
                className="min-w-0 flex-1 bg-transparent text-sm text-ink-bright placeholder:text-ink-muted focus:outline-none"
              />
              <IconButton
                type="submit"
                size="sm"
                label="Ask Orchestrator"
                disabled={!askDraft.trim()}
                variant={askDraft.trim() ? "primary" : "quiet"}
              >
                <ArrowUp />
              </IconButton>
            </form>
          </div>
        );
      case "projects":
        return projects.length === 0 ? (
          <Text as="p" size="meta" tone="muted" className="px-1 py-1">
            No projects in this Space yet
          </Text>
        ) : (
          <div className="flex flex-col gap-0.5" onClick={(event) => event.stopPropagation()}>
            {projects.slice(0, 6).map((project) => (
              <button
                key={project.id}
                type="button"
                onClick={() =>
                  requestOpenRoute(
                    `/spaces/${encodeURIComponent(spaceId)}/tasks/${encodeURIComponent(project.id)}`,
                  )
                }
                className="flex items-center justify-between gap-2 rounded-md px-2 py-1.5 text-left transition-colors hover:bg-row-hover"
              >
                <div className="min-w-0">
                  <Text as="div" bare size="control" className="truncate font-medium">
                    {project.name}
                  </Text>
                  {project.repository_url ? (
                    <Text as="div" bare size="meta" tone="muted" className="truncate">
                      {shortRepoName(project.repository_url)}
                    </Text>
                  ) : null}
                </div>
                <Text as="span" bare size="meta" tone="muted" className="shrink-0 tabular-nums">
                  {project.done_count}/{project.task_count}
                </Text>
              </button>
            ))}
          </div>
        );
      case "needs_you":
        return needsYouThreads.length === 0 ? (
          <Text as="p" size="meta" tone="muted" className="px-1 py-1">
            Nothing waiting on you
          </Text>
        ) : (
          <div className="flex flex-col gap-0.5" onClick={(event) => event.stopPropagation()}>
            {needsYouThreads.slice(0, 4).map((thread) => (
              <ThreadRow
                key={thread.id}
                face={<AgentAvatar agent={agentOf(thread.agent_id)} face />}
                title={thread.title || "Untitled thread"}
                state="waiting"
                onOpen={() => openThread(thread)}
              />
            ))}
          </div>
        );
      case "agents":
        return agentChannels.length === 0 ? (
          <Text as="p" size="meta" tone="muted" className="px-1 py-1">
            No agents in this Space
          </Text>
        ) : (
          <div className="flex flex-col gap-0.5" onClick={(event) => event.stopPropagation()}>
            {agentChannels.slice(0, 5).map((channel) => {
              const agent = agentOf(channel.agent_id);
              return (
                <ThreadRow
                  key={channel.id}
                  face={<AgentAvatar agent={agent} face />}
                  title={channel.title || agent?.name || "Agent"}
                  onOpen={() => openChannel(channel)}
                />
              );
            })}
          </div>
        );
      case "recent":
        return recentThreads.length === 0 ? (
          <Text as="p" size="meta" tone="muted" className="px-1 py-1">
            No recent activity today
          </Text>
        ) : (
          <div className="flex flex-col gap-0.5" onClick={(event) => event.stopPropagation()}>
            {recentThreads.slice(0, 4).map((thread) => (
              <ThreadRow
                key={thread.id}
                face={<AgentAvatar agent={agentOf(thread.agent_id)} face />}
                title={thread.title || "Untitled thread"}
                onOpen={() => openThread(thread)}
              />
            ))}
          </div>
        );
      case "connectors":
        return (
          <div className="flex items-center gap-2.5 px-1 py-1">
            <Plug className="h-4 w-4 shrink-0 text-ink-muted" aria-hidden="true" />
            <Text as="span" bare size="control" tone="muted" className="truncate">
              Connect apps and MCP servers
            </Text>
          </div>
        );
      case "skills":
        return skills.length === 0 ? (
          <Text as="p" size="meta" tone="muted" className="px-1 py-1">
            No skills configured
          </Text>
        ) : (
          <div className="flex flex-col gap-0.5">
            {skills.slice(0, 4).map((skill) => (
              <div key={skill} className="flex items-center gap-2.5 rounded px-1.5 py-1">
                <SkillIcon id={skill} />
                <Text as="span" bare size="control" className="truncate">
                  {formatSkillLabel(skill)}
                </Text>
              </div>
            ))}
          </div>
        );
      case "memory":
        return memories.length === 0 ? (
          <Text as="p" size="meta" tone="muted" className="px-1 py-1">
            No memories saved yet
          </Text>
        ) : (
          <div className="flex flex-col gap-0.5">
            {memories.slice(0, 4).map((memory) => (
              <div key={memory.id} className="flex items-center gap-2.5 rounded px-1.5 py-1">
                <Brain className="h-4 w-4 shrink-0 text-ink-muted" aria-hidden="true" />
                <Text as="span" bare size="control" className="truncate">
                  {memory.title}
                </Text>
              </div>
            ))}
          </div>
        );
    }
  };

  const renderPane = (pane: HubPaneItem) => {
    const isDragging = draggingKey === pane.key;
    const isDropTarget = dropTargetKey === pane.key && draggingKey !== pane.key;
    const isFocused = focusedPane?.key === pane.key;
    const title = paneTitle(pane);
    const isTerminal = pane.kind === "terminal";
    const PaneIcon = PANE_ICONS[pane.kind];

    return (
      <section
        data-hub-pane={pane.key}
        onPointerDown={(event) => {
          setFocusedKey(pane.key);
          startPaneDrag(pane.key, event);
        }}
        className={cn(
          "group relative flex h-full min-h-0 min-w-0 flex-1 flex-col overflow-hidden text-left transition-colors",
          hasBackdrop ? "bg-charcoal-bg/85" : "bg-charcoal-bg",
          isDragging && "opacity-35",
          isDropTarget && "bg-row-hover/60 ring-1 ring-inset ring-ink-muted",
        )}
      >
        <header className="relative flex h-8 shrink-0 select-none items-center justify-between gap-2 px-2.5">
          <div className="flex min-w-0 items-center gap-1.5">
            <PaneIcon
              className="h-3.5 w-3.5 shrink-0 text-ink-muted opacity-70"
              aria-hidden="true"
            />
            <Text
              as="h2"
              bare
              size="meta"
              tone={isFocused ? "bright" : "muted"}
              className="truncate font-medium"
            >
              {title}
            </Text>
          </div>
          <GripHorizontal
            className="absolute top-1.5 left-1/2 h-3.5 w-3.5 -translate-x-1/2 cursor-grab text-ink-muted opacity-0 transition-opacity group-hover:opacity-70 hover:opacity-100 active:cursor-grabbing"
            aria-hidden="true"
          />
          <div
            className="flex shrink-0 items-center gap-0.5"
            onClick={(event) => event.stopPropagation()}
          >
            {!isTerminal ? (
              <IconButton
                label={`Expand ${title}`}
                size="sm"
                className="opacity-0 transition-opacity group-hover:opacity-100"
                onClick={() => {
                  if (suppressClickRef.current) return;
                  if (pane.kind === "projects") {
                    requestOpenRoute(`/spaces/${encodeURIComponent(spaceId)}/tasks`);
                    return;
                  }
                  setView(pane.kind);
                }}
              >
                <ArrowUpRight />
              </IconButton>
            ) : null}
            {panes.length > 1 ? (
              <IconButton
                label={`Close ${title}`}
                size="sm"
                className="opacity-0 transition-opacity group-hover:opacity-100"
                onClick={() => removePane(pane.key)}
              >
                <X />
              </IconButton>
            ) : null}
          </div>
        </header>
        <div
          className={cn(
            "min-h-0 flex-1",
            isTerminal ? "flex flex-col overflow-hidden" : "misty-scrollbar-stable overflow-y-auto p-3",
          )}
        >
          {renderPaneBody(pane)}
        </div>
      </section>
    );
  };

  const renderTiledLayout = () => {
    if (panes.length === 1) {
      return <div className="flex min-h-0 min-w-0 flex-1">{renderPane(panes[0]!)}</div>;
    }
    if (panes.length === 2) {
      return (
        <SplitPanes
          direction="horizontal"
          autoSaveId={`hub-ws-2-${spaceId}-${activeWorkspace.id}`}
          className="min-h-0 min-w-0 flex-1"
        >
          <SplitPane id={panes[0]!.key} order={1} defaultSize={55} minSize={20} className="flex min-h-0 min-w-0">
            {renderPane(panes[0]!)}
          </SplitPane>
          <SplitHandle direction="horizontal" label="Resize panes" seam />
          <SplitPane id={panes[1]!.key} order={2} defaultSize={45} minSize={20} className="flex min-h-0 min-w-0">
            {renderPane(panes[1]!)}
          </SplitPane>
        </SplitPanes>
      );
    }

    const leftPanes = panes.slice(0, 2);
    const rightPanes = panes.slice(2);
    const rightRows: HubPaneItem[][] = [];
    for (let i = 0; i < rightPanes.length; i += 2) {
      rightRows.push(rightPanes.slice(i, i + 2));
    }

    return (
      <SplitPanes
        direction="horizontal"
        autoSaveId={`hub-ws-outer-${spaceId}-${activeWorkspace.id}`}
        className="min-h-0 min-w-0 flex-1"
      >
        <SplitPane
          id="master"
          order={1}
          defaultSize={52}
          minSize={24}
          className="flex h-full min-h-0 min-w-0 flex-col"
        >
          <SplitPanes
            direction="vertical"
            className="min-h-0 min-w-0 flex-1"
          >
            <SplitPane
              key={leftPanes[0]!.key}
              id={leftPanes[0]!.key}
              order={1}
              defaultSize={58}
              minSize={20}
              className="flex h-full min-h-0 min-w-0 flex-col"
            >
              {renderPane(leftPanes[0]!)}
            </SplitPane>
            <SplitHandle direction="vertical" label="Resize left panes" seam />
            <SplitPane
              key={leftPanes[1]!.key}
              id={leftPanes[1]!.key}
              order={2}
              defaultSize={42}
              minSize={18}
              className="flex h-full min-h-0 min-w-0 flex-col"
            >
              {renderPane(leftPanes[1]!)}
            </SplitPane>
          </SplitPanes>
        </SplitPane>

        <SplitHandle direction="horizontal" label="Resize columns" seam />

        <SplitPane
          id="slave"
          order={2}
          defaultSize={48}
          minSize={24}
          className="flex h-full min-h-0 min-w-0 flex-col"
        >
          {rightRows.length === 1 && rightRows[0]!.length === 1 ? (
            renderPane(rightRows[0]![0]!)
          ) : (
            <SplitPanes
              direction="vertical"
              className="min-h-0 min-w-0 flex-1"
            >
              {rightRows.map((row, rowIdx) => (
                <div key={`row-${rowIdx}`} className="contents">
                  {rowIdx > 0 ? (
                    <SplitHandle direction="vertical" label="Resize right rows" seam />
                  ) : null}
                  <SplitPane
                    id={`row-${rowIdx}`}
                    order={rowIdx + 1}
                    defaultSize={Math.floor(100 / rightRows.length)}
                    minSize={16}
                    className="flex h-full min-h-0 min-w-0 flex-col"
                  >
                    {row.length === 1 ? (
                      renderPane(row[0]!)
                    ) : (
                      <SplitPanes
                        direction="horizontal"
                        className="min-h-0 min-w-0 flex-1"
                      >
                        <SplitPane
                          key={row[0]!.key}
                          id={row[0]!.key}
                          order={1}
                          defaultSize={50}
                          minSize={20}
                          className="flex h-full min-h-0 min-w-0 flex-col"
                        >
                          {renderPane(row[0]!)}
                        </SplitPane>
                        <SplitHandle direction="horizontal" label="Resize row panes" seam />
                        <SplitPane
                          key={row[1]!.key}
                          id={row[1]!.key}
                          order={2}
                          defaultSize={50}
                          minSize={20}
                          className="flex h-full min-h-0 min-w-0 flex-col"
                        >
                          {renderPane(row[1]!)}
                        </SplitPane>
                      </SplitPanes>
                    )}
                  </SplitPane>
                </div>
              ))}
            </SplitPanes>
          )}
        </SplitPane>
      </SplitPanes>
    );
  };

  const draggingPane = draggingKey ? panes.find((p) => p.key === draggingKey) : undefined;
  const dropTargetPane = dropTargetKey ? panes.find((p) => p.key === dropTargetKey) : undefined;

  return (
    <FramedPage
      autoSaveId="space-hub"
      headerLine={false}
      header={
        view === "dashboard" ? (
          <HubControlBar
            workspaces={wsState.workspaces}
            activeWorkspace={activeWorkspace}
            focusedLabel={focusedLabel}
            orchestratorName={hub.name || "Orchestrator"}
            hasBackdrop={hasBackdrop}
            terminals={terminals}
            needsYouThreads={needsYouThreads}
            recentThreads={recentThreads}
            onSelectWorkspace={selectWorkspace}
            onCreateWorkspace={createWorkspace}
            onRenameWorkspace={renameWorkspace}
            onDeleteWorkspace={deleteWorkspace}
            onResetWorkspace={resetWorkspace}
            onAddPane={(kind) => addPane(kind)}
            onAttachTerminal={attachTerminal}
            onOpenThread={openThread}
          />
        ) : (
          <FramedBar
            start={
              <div className="flex min-w-0 items-center gap-1.5">
                <IconButton label="Back to Hub" onClick={() => setView("dashboard")}>
                  <ArrowLeft />
                </IconButton>
                <Text size="title" tone="bright" as="h1" className="min-w-0">
                  <OverflowFadeText>{subpageTitle[view]}</OverflowFadeText>
                </Text>
              </div>
            }
          />
        )
      }
    >
      {view === "orchestrator" ? (
        <ToolSuspense label="Loading the conversation" what="Orchestrator">
          <HubThread spaceId={spaceId} hub={hub} />
        </ToolSuspense>
      ) : view === "devices" ? (
        <div className="mx-auto w-full max-w-5xl p-4">
          <HubComputers spaceId={spaceId} channels={agentChannels} threads={allThreads} />
        </div>
      ) : view === "needs_you" ? (
        <div className="mx-auto w-full max-w-3xl p-4">
          {needsYouThreads.length === 0 ? (
            <EmptyState title="Nothing waiting on you" />
          ) : (
            <div className="flex flex-col gap-1">
              {needsYouThreads.map((thread) => (
                <ThreadRow
                  key={thread.id}
                  face={<AgentAvatar agent={agentOf(thread.agent_id)} face />}
                  title={thread.title || "Untitled thread"}
                  state="waiting"
                  onOpen={() => openThread(thread)}
                />
              ))}
            </div>
          )}
        </div>
      ) : view === "agents" ? (
        <div className="mx-auto w-full max-w-3xl p-4">
          {agentChannels.length === 0 ? (
            <EmptyState title="No agents yet" />
          ) : (
            <div className="flex flex-col gap-1">
              {agentChannels.map((channel) => {
                const agent = agentOf(channel.agent_id);
                return (
                  <ThreadRow
                    key={channel.id}
                    face={<AgentAvatar agent={agent} face />}
                    title={channel.title || agent?.name || "Agent"}
                    line={agent?.engine ? `${agent.engine}` : undefined}
                    onOpen={() => openChannel(channel)}
                  />
                );
              })}
            </div>
          )}
        </div>
      ) : view === "recent" ? (
        <div className="mx-auto w-full max-w-3xl p-4">
          {recentThreads.length === 0 ? (
            <EmptyState title="No recent activity today" />
          ) : (
            <div className="flex flex-col gap-1">
              {recentThreads.map((thread) => (
                <ThreadRow
                  key={thread.id}
                  face={<AgentAvatar agent={agentOf(thread.agent_id)} face />}
                  title={thread.title || "Untitled thread"}
                  onOpen={() => openThread(thread)}
                />
              ))}
            </div>
          )}
        </div>
      ) : view === "connectors" ? (
        <div className="mx-auto w-full max-w-3xl p-4">
          <ConnectedAppsSection />
        </div>
      ) : view === "skills" ? (
        <div className="mx-auto w-full max-w-3xl p-4">
          <HubSkillsSection
            spaceId={spaceId}
            hub={hub}
            skills={skills}
            agentChannels={agentChannels}
            save={saveHub}
            onConversationsChanged={() => void refreshConversations()}
            onOpenChannel={openChannel}
          />
        </div>
      ) : view === "memory" ? (
        <div className="mx-auto w-full max-w-3xl p-4">
          <HubMemorySection
            spaceId={spaceId}
            memories={memories}
            onMemoriesChanged={() => void refreshMemories()}
          />
        </div>
      ) : isDesktop ? (
        <div className="flex min-h-0 min-w-0 flex-1">{renderTiledLayout()}</div>
      ) : (
        <div className="misty-scrollbar-stable flex min-h-0 flex-1 flex-col divide-y divide-charcoal-border overflow-y-auto">
          {panes.map((pane) => (
            <div key={pane.key} className="flex min-h-[200px]">
              {renderPane(pane)}
            </div>
          ))}
        </div>
      )}

      {draggingPane ? (
        <div
          ref={dragGhostRef}
          aria-hidden="true"
          style={{
            transform: `translate3d(${dragPosRef.current.x - 24}px, ${dragPosRef.current.y - 20}px, 0)`,
          }}
          className="pointer-events-none fixed top-0 left-0 z-(--stack-modal) flex items-center gap-2 rounded-md border border-charcoal-border-strong bg-charcoal-card px-3 py-1.5 text-xs"
        >
          <GripVertical className="h-3.5 w-3.5 shrink-0 text-ink-muted" />
          <Text as="span" bare size="meta" tone="bright" className="font-medium">
            {paneTitle(draggingPane)}
          </Text>
          {dropTargetPane && dropTargetPane.key !== draggingPane.key ? (
            <Text as="span" bare size="meta" tone="muted">
              → {paneTitle(dropTargetPane)}
            </Text>
          ) : null}
        </div>
      ) : null}
    </FramedPage>
  );
}
