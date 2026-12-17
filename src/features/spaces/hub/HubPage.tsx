import { listen } from "@tauri-apps/api/event";
import { ArrowLeft, GripVertical } from "lucide-react";
import { useCallback, useEffect, useMemo, useState } from "react";
import {
  EmptyState,
  ErrorState,
  FramedBar,
  FramedPage,
  IconButton,
  PaneLoading,
  Surface,
  Text,
  ThreadRow,
  ToolSuspense,
  lazyTool,
} from "@misty/ui";
import { useContentBackdrop } from "@/features/app-windows";
import { useRemoteDevicesStore } from "@/features/account";
import { spaceCoreEvent } from "@/features/spaces/list/apply_realtime_event";
import { spacesAPI } from "@/features/spaces/api/api";
import type { SpaceConversation, SpaceEvent } from "@/features/spaces/api/dto/entities";
import { tasksAPI } from "@/features/spaces/tasks/tasks_api";
import type { SpaceProject } from "@/features/spaces/tasks/task_types";
import { requestOpenRoute } from "@/shared/lib/open_route";
import { hasTauriInternals } from "@/shared/platform/tauri";
import {
  AgentAvatar,
  agentThreadPath,
  ConnectedAppsSection,
  TERMINAL_CLOSED_EVENT,
  TERMINAL_STATE_EVENT,
  terminalAPI,
  usePersonalAgentsStore,
  type KeptTerminal,
} from "@/features/agents";
import { hubAPI, type SpaceHub, type SpaceHubMemory, type SpaceHubPatch } from "./hub_api";
import { syncHubAgent } from "./hub_channel";
import { HubComputers } from "./HubComputers";
import { HubControlBar } from "./HubControlBar";
import { HubMemorySection } from "./HubMemorySection";
import { HubSkillsSection } from "./HubSkillsSection";
import {
  finishedToday,
  isWaiting,
  runningThreads,
  useHubThreads,
  type HubThreadRow,
} from "./hub_live";

import { TILE_TITLES, type HubPaneItem } from "./hub_workspaces";
import { useHubWorkspaceControls } from "./use_hub_workspace_controls";
import { useHubPaneDrag } from "./use_hub_pane_drag";
import { HubWorkspaceLayout } from "./HubWorkspaceLayout";
import { HubTile } from "./HubTile";
const HubThread = lazyTool(() => import("./HubThread"));

function threadRoute(spaceId: string, thread: HubThreadRow): string {
  return agentThreadPath(spaceId, thread.conversation_id, thread.id);
}

function channelRoute(spaceId: string, channelId: string): string {
  return agentThreadPath(spaceId, channelId);
}

export function HubPage({ spaceId, terminalScope }: { spaceId: string; terminalScope: string }) {
  const {
    view,
    setView,
    wsState,
    activeWorkspace,
    focusedKey,
    setFocusedKey,
    addPane,
    removePane,
    selectWorkspace,
    createWorkspace,
    renameWorkspace,
    deleteWorkspace,
    resetWorkspace,
    attachTerminal,
    swapPanes,
  } = useHubWorkspaceControls(spaceId);
  const { draggingKey, dropTargetKey, suppressClickRef, dragGhostRef, dragPosRef, startPaneDrag } =
    useHubPaneDrag(activeWorkspace.id, swapPanes);
  const [askDraft, setAskDraft] = useState("");
  const [hub, setHub] = useState<SpaceHub | null>(null);
  const [conversations, setConversations] = useState<SpaceConversation[]>([]);
  const [projects, setProjects] = useState<SpaceProject[]>([]);
  const [memories, setMemories] = useState<SpaceHubMemory[]>([]);
  const [terminals, setTerminals] = useState<KeptTerminal[]>([]);
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState<string | null>(null);
  const hasBackdrop = useContentBackdrop((state) => Boolean(state.url && state.opacity > 0));
  const { threads } = useHubThreads(spaceId);
  const personalAgents = usePersonalAgentsStore((state) => state.agents);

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
    if (hub?.space_id === spaceId) void syncHubAgent(spaceId, hub).catch(() => undefined);
  }, [spaceId, hub, memories]);

  const agentChannels = useMemo(
    () => conversations.filter((conv) => conv.kind === "agent" && conv.id !== hub?.conversation_id),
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

  const subpageTitle = { ...TILE_TITLES, orchestrator: hub.name || "Orchestrator" };
  const openThread = (thread: HubThreadRow) => {
    requestOpenRoute(threadRoute(spaceId, thread));
  };

  const openChannel = (channel: SpaceConversation) => {
    requestOpenRoute(channelRoute(spaceId, channel.id));
  };

  const panes = activeWorkspace.panes;
  const focusedPane = panes.find((p) => p.key === focusedKey) ?? panes[0];
  const focusedLabel = focusedPane ? paneTitle(focusedPane).toLowerCase() : "hub";

  const renderPane = (pane: HubPaneItem) => (
    <HubTile
      key={pane.key}
      pane={pane}
      title={paneTitle(pane)}
      focused={pane.key === focusedPane?.key}
      dragging={draggingKey === pane.key}
      dropTarget={dropTargetKey === pane.key && draggingKey !== pane.key}
      hasBackdrop={hasBackdrop}
      onFocusPane={() => setFocusedKey(pane.key)}
      onDragPane={(event) => startPaneDrag(pane.key, event)}
      onClose={panes.length > 1 ? () => removePane(pane.key) : undefined}
      onExpand={() => {
        if (suppressClickRef.current) return;
        if (pane.kind === "projects")
          requestOpenRoute(`/spaces/${encodeURIComponent(spaceId)}/tasks`);
        else setView(pane.kind);
      }}
      hub={hub}
      terminalScope={terminalScope}
      terminals={terminals}
      onTerminalsChanged={refreshTerminals}
      spaceId={spaceId}
      agentChannels={agentChannels}
      allThreads={allThreads}
      needsYouThreads={needsYouThreads}
      recentThreads={recentThreads}
      liveCount={liveThreads.length}
      onOpenThread={openThread}
      onOpenChannel={openChannel}
      projects={projects}
      memories={memories}
      askDraft={askDraft}
      onAskChange={setAskDraft}
    />
  );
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
                  {subpageTitle[view]}
                </Text>
              </div>
            }
          />
        )
      }
    >
      {view === "orchestrator" ? (
        <ToolSuspense label="Loading the conversation" what="Orchestrator">
          <HubThread
            spaceId={spaceId}
            hub={hub}
            askDraft={askDraft}
            onDraftReady={() => setAskDraft("")}
          />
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
      ) : (
        <HubWorkspaceLayout
          spaceId={spaceId}
          activeWorkspace={activeWorkspace}
          renderPane={renderPane}
        />
      )}
      {draggingPane ? (
        <Surface
          tone="card"
          radius="lg"
          edge="hairline"
          raised
          ref={dragGhostRef}
          aria-hidden="true"
          style={{
            transform: `translate3d(${dragPosRef.current.x - 24}px, ${dragPosRef.current.y - 20}px, 0)`,
          }}
          className="pointer-events-none fixed top-0 left-0 z-(--stack-modal) flex max-w-xs items-center gap-2 px-3 py-1.5"
        >
          <GripVertical aria-hidden />
          <Text size="meta" tone="bright" weight="medium">
            {paneTitle(draggingPane)}
          </Text>
          {dropTargetPane && dropTargetPane.key !== draggingPane.key ? (
            <Text size="meta" tone="muted">
              → {paneTitle(dropTargetPane)}
            </Text>
          ) : null}
        </Surface>
      ) : null}
    </FramedPage>
  );
}
