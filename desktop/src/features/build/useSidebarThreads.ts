import { useCallback, useEffect, useMemo } from "react";
import { useShallow } from "zustand/react/shallow";
import { parentConversationIdOf } from "@misty/agent-kit/conversation/conversationsApi";
import { diskPathOf } from "@misty/core/project/remoteFolder";
import { useHostsStore, useRemoteDevicesStore } from "@features/account";
import { useCurrentDeviceId } from "@features/account/remoteDevices";
import type { TerminalAgentId } from "@features/agents";
import { useChatAgentsByParent } from "@features/agents/transcript";
import {
  classifySessionStatus,
  useServerConversations,
  useSessionRegistry,
  type UnifiedSessionStatus,
} from "@features/agents/sessions";
import {
  buildFolderThreadTree,
  splitPinnedThreads,
  type BuildSidebarThreadNode,
} from "./buildThreadTree";
import {
  autoTitleFromPrompt,
  getBuildThreadsState,
  noteThreadEngine,
  resolveBuildThreadHostState,
  updateBuildThread,
  useArchivedBuildThreads,
  useBuildThreads,
  useBuildThreadsState,
  type BuildThread,
} from "./buildThreads";
import { chatStateOf, useSettledStates, type ChatState } from "./list/chatState";
import { useChatFacts } from "./list/chatFacts";
import { isEmptyChat, isListed, useBuildListView } from "./list/listView";
import type { RemoteBuildFolderGroupData } from "./BuildRemoteFolderGroup";
import { repositoryNameFromPath, useRepositoryRegistry } from "./repositoryRegistry";
import { useListedSwarms } from "./swarm/SwarmList";
import { useUnsentTexts } from "./workspaces/useSessionDraft";
import {
  sessionNeedsApproval,
  useWorkspaceStructuredSessionStore,
} from "./workspaces/workspaceStructuredSessionStore";

/** The chats Build's sidebar lists, by folder and computer, and where each of them stands. */
export function useSidebarThreads(account: string, scope: string, activeThreadId?: string) {
  const remoteDevices = useRemoteDevicesStore((state) => state.devices);
  const hostDevices = useHostsStore((state) => state.devices);
  const currentDeviceId = useCurrentDeviceId();

  const combinedDevices = useMemo(() => {
    const merged = new Map<
      string,
      {
        id: string;
        name: string;
        online?: boolean;
        host_online?: boolean;
        remote_control?: boolean;
        revoked_at?: string | null;
      }
    >();
    for (const dev of hostDevices) merged.set(dev.id, dev);
    for (const dev of remoteDevices) {
      merged.set(dev.id, { ...merged.get(dev.id), ...dev });
    }
    return [...merged.values()];
  }, [hostDevices, remoteDevices]);

  const rawRepos = useRepositoryRegistry(scope);
  const repos = useMemo(
    () =>
      rawRepos
        .filter((repo) => !repo.hidden)
        .sort((a, b) => Number(!!b.pinned) - Number(!!a.pinned) || a.name.localeCompare(b.name)),
    [rawRepos],
  );
  const repoIds = useMemo(() => new Set(repos.map((repo) => repo.id)), [repos]);
  const view = useBuildListView(scope);
  const everyThread = useBuildThreadsState(scope).threads;
  // Text left behind in a chat that was never sent keeps its row, named after that text.
  const unsent = useUnsentTexts(account, activeThreadId);
  // Only an automation's chat is listed for being open, so going between others changes no list and draws no rows.
  const openAutomationId = everyThread.find(
    (thread) => thread.id === activeThreadId && thread.origin === "automation",
  )?.id;
  const listed = useCallback(
    (all: readonly BuildThread[]) =>
      all.flatMap((thread) => {
        if (isListed(thread, view, openAutomationId)) return [thread];
        const text = isEmptyChat(thread) ? unsent[thread.id] : undefined;
        return text ? [{ ...thread, title: autoTitleFromPrompt(text) }] : [];
      }),
    [openAutomationId, unsent, view],
  );
  const allBuildThreads = useMemo(() => listed(everyThread), [everyThread, listed]);
  const unarchivedThreads = useBuildThreads(scope);
  const swarms = useListedSwarms(unarchivedThreads);
  const threads = useMemo(() => listed(unarchivedThreads), [listed, unarchivedThreads]);
  const allArchived = useArchivedBuildThreads(scope);
  const archivedThreads = useMemo(() => listed(allArchived), [allArchived, listed]);
  const serverConversations = useServerConversations((state) =>
    state.account === account ? state.byId : null,
  );

  const watchedParentIds = useMemo(() => {
    const ids = new Set<string>(threads.map((thread) => thread.id));
    if (serverConversations) {
      let added = true;
      while (added) {
        added = false;
        for (const row of Object.values(serverConversations)) {
          if (row.archived_at || ids.has(row.id)) continue;
          const parentId = parentConversationIdOf(row);
          if (parentId && ids.has(parentId)) {
            ids.add(row.id);
            added = true;
          }
        }
      }
    }
    return Array.from(ids);
  }, [serverConversations, threads]);

  const liveAgentsByParent = useChatAgentsByParent(watchedParentIds);
  const liveStatusByThread = useWorkspaceStructuredSessionStore(
    useShallow((state) => {
      const next: Record<string, UnifiedSessionStatus> = {};
      for (const id of watchedParentIds) {
        const live = state.sessions[id];
        if (!live?.activeRunId) continue;
        next[id] = sessionNeedsApproval(live) ? "needs_you" : "working";
      }
      return next;
    }),
  );
  // A message can wait in the queue for another agent than the one the thread is set to by then.
  const runningEngines = useWorkspaceStructuredSessionStore(
    useShallow((state) => {
      const next: Record<string, string> = {};
      for (const { id } of allBuildThreads) {
        const live = state.sessions[id];
        const engine = live?.activeRunId ? live.activeTurnSettings?.engine : undefined;
        if (engine) next[id] = engine;
      }
      return next;
    }),
  );
  useEffect(() => {
    for (const [id, engine] of Object.entries(runningEngines))
      noteThreadEngine(scope, id, engine as TerminalAgentId);
  }, [runningEngines, scope]);
  const registryStatusByThread = useSessionRegistry(
    useShallow((state) => {
      const next: Record<string, UnifiedSessionStatus> = {};
      for (const id of watchedParentIds) {
        const status = state.sessionsById[id]?.status;
        if (status && status !== "idle") next[id] = status;
      }
      return next;
    }),
  );

  const failedHere = useWorkspaceStructuredSessionStore(
    useShallow((state) =>
      watchedParentIds.filter((id) => {
        const live = state.sessions[id];
        return live && !live.activeRunId && live.runs.at(-1)?.status === "failed";
      }),
    ),
  );

  useEffect(() => {
    if (!activeThreadId) return;
    const all = getBuildThreadsState(scope).threads;
    const byId = new Map(all.map((item) => [item.id, item]));
    const seen = new Set<string>([activeThreadId]);
    let cursor = byId.get(activeThreadId)?.parentThreadId;
    while (cursor && !seen.has(cursor)) {
      seen.add(cursor);
      const ancestor = byId.get(cursor);
      if (!ancestor) break;
      if (ancestor.childrenFolded) {
        updateBuildThread(scope, ancestor.id, { childrenFolded: false }, false);
      }
      cursor = ancestor.parentThreadId;
    }
  }, [activeThreadId, scope]);

  const statusByThread = useMemo(() => {
    const map: Record<string, UnifiedSessionStatus> = {};
    for (const id of watchedParentIds) {
      const serverRow = serverConversations?.[id];
      const serverStatus = serverRow ? classifySessionStatus(serverRow.status) : "idle";
      map[id] =
        liveStatusByThread[id] ??
        registryStatusByThread[id] ??
        (serverStatus !== "idle" ? serverStatus : "idle");
    }
    return map;
  }, [liveStatusByThread, registryStatusByThread, serverConversations, watchedParentIds]);

  const { pulls, work } = useChatFacts();
  const signs = useMemo(() => {
    const failed = new Set(failedHere);
    return [...threads, ...archivedThreads].map((thread) => ({
      id: thread.id,
      archived: Boolean(thread.archived),
      status: statusByThread[thread.id] ?? "idle",
      failedHere: failed.has(thread.id),
      work: work[thread.id],
      pull: pulls[thread.id],
    }));
  }, [archivedThreads, failedHere, pulls, statusByThread, threads, work]);
  const stateNow = useMemo<Record<string, ChatState>>(
    () => Object.fromEntries(signs.map((sign) => [sign.id, chatStateOf(sign)])),
    [signs],
  );
  const stateByThread = useSettledStates(stateNow);

  const hostStateByThread = useMemo(() => {
    const map = new Map<string, ReturnType<typeof resolveBuildThreadHostState>>();
    for (const thread of threads) {
      map.set(thread.id, resolveBuildThreadHostState(thread, currentDeviceId, combinedDevices));
    }
    return map;
  }, [combinedDevices, currentDeviceId, threads]);

  const threadsByFolder = useMemo(() => {
    const map = new Map<string, BuildThread[]>();
    for (const thread of threads) {
      const list = map.get(thread.folderId) ?? [];
      list.push(thread);
      map.set(thread.folderId, list);
    }
    return map;
  }, [threads]);

  const allThreadsByFolder = useMemo(() => {
    const map = new Map<string, BuildThread[]>();
    for (const thread of allBuildThreads) {
      const list = map.get(thread.folderId) ?? [];
      list.push(thread);
      map.set(thread.folderId, list);
    }
    return map;
  }, [allBuildThreads]);

  const { threadTreesByFolder, pinnedNodes } = useMemo(() => {
    const map = new Map<string, BuildSidebarThreadNode[]>();
    const pinnedById = new Map<string, BuildSidebarThreadNode>();
    for (const repo of repos) {
      const folderThreads = threadsByFolder.get(repo.id) ?? [];
      const allFolderThreads = allThreadsByFolder.get(repo.id) ?? folderThreads;
      const { pinned, rest } = splitPinnedThreads(
        buildFolderThreadTree({
          folderThreads,
          allFolderThreads,
          statusByThread,
          serverConversations,
          liveAgentsByParent,
        }),
      );
      map.set(repo.id, rest);
      for (const node of pinned) pinnedById.set(node.id, node);
    }
    return { threadTreesByFolder: map, pinnedNodes: pinnedById };
  }, [
    allThreadsByFolder,
    liveAgentsByParent,
    repos,
    serverConversations,
    statusByThread,
    threadsByFolder,
  ]);

  // Remote threads synced from other computers whose folder isn't registered locally.
  const remoteGroups = useMemo<RemoteBuildFolderGroupData[]>(() => {
    const grouped = new Map<string, RemoteBuildFolderGroupData>();
    for (const thread of threads) {
      if (thread.pinned || repoIds.has(thread.folderId)) continue;
      if (!thread.remoteOnly && !thread.hostDeviceId) continue;
      const hostState = hostStateByThread.get(thread.id);
      if (!hostState?.isRemote) continue;
      const hostDeviceId = hostState.hostDeviceId || thread.hostDeviceId || "remote";
      const hostDeviceName = hostState.hostDeviceName || thread.hostDeviceName || "Other computer";
      const folderName =
        thread.folderName || repositoryNameFromPath(diskPathOf(thread.folderPath)) || "Folder";
      const key = `${hostDeviceId}:${thread.folderId}`;
      const existing = grouped.get(key);
      if (existing) {
        existing.threads.push(thread);
      } else {
        grouped.set(key, {
          key,
          folderId: thread.folderId,
          folderName,
          hostDeviceId,
          hostDeviceName,
          offline: hostState.offline,
          threads: [thread],
        });
      }
    }
    return [...grouped.values()];
  }, [hostStateByThread, repoIds, threads]);

  const isThreadOffline = useCallback(
    (thread: BuildThread) => Boolean(hostStateByThread.get(thread.id)?.offline),
    [hostStateByThread],
  );
  const threadOfflineName = useCallback(
    (thread: BuildThread) => hostStateByThread.get(thread.id)?.hostDeviceName,
    [hostStateByThread],
  );

  const pinnedThreads = useMemo(
    () =>
      threads
        .filter((t) => t.pinned && !t.archived)
        .sort((a, b) => (a.pinOrder ?? 9999) - (b.pinOrder ?? 9999) || b.updatedAt - a.updatedAt),
    [threads],
  );
  return {
    combinedDevices,
    currentDeviceId,
    repos,
    view,
    swarms,
    unarchivedThreads,
    threads,
    archivedThreads,
    pinnedThreads,
    pinnedNodes,
    serverConversations,
    statusByThread,
    signs,
    stateNow,
    stateByThread,
    hostStateByThread,
    threadsByFolder,
    threadTreesByFolder,
    remoteGroups,
    isThreadOffline,
    threadOfflineName,
  };
}
