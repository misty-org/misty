import { useCallback, useState } from "react";
import {
  parentConversationIdOf,
  type ServerConversation,
} from "@misty/work/conversation/conversations_api";
import type { WorkspaceView } from "@/features/app-windows";
import type { TerminalAgentId } from "@/features/agents";
import { useSessionRegistry } from "@/features/sessions";
import { openWorkPage } from "@/desktop/shell/DesktopLayout/navbar/space_navigation";
import {
  buildThreadPath,
  ensureChildBuildThread,
  getBuildThreadsState,
  toggleBuildThreadChildrenFold,
  type BuildThread,
  type BuildThreadHostState,
} from "./build_threads";
import type { BuildSidebarThreadNode } from "./build_thread_tree";
import { updateLocalRepository, type LocalRepositoryEntry } from "./repository_registry";
import { loadServerTurns } from "./workspaces/session_saving";

/** Opens a chat of the sidebar, or an agent one of them started. */
export function useOpenSidebarThread({
  scope,
  hostStateByThread,
  serverConversations,
  onOpen,
}: {
  scope: string;
  hostStateByThread: ReadonlyMap<string, BuildThreadHostState>;
  serverConversations: Readonly<Record<string, ServerConversation>> | null;
  onOpen(view: WorkspaceView): void;
}) {
  const openThread = useCallback(
    (thread: BuildThread) => {
      const hostState = hostStateByThread.get(thread.id);
      if (hostState?.offline || thread.remoteOnly) {
        void loadServerTurns(thread.id).catch(() => undefined);
      }
      openWorkPage(buildThreadPath(thread.id), onOpen);
    },
    [hostStateByThread, onOpen],
  );

  const openChildNode = useCallback(
    (repo: LocalRepositoryEntry, node: BuildSidebarThreadNode) => {
      if (node.thread) {
        openThread(node.thread);
        return;
      }
      const materializeServerChild = (
        row: NonNullable<BuildSidebarThreadNode["serverConversation"]>,
      ) => {
        const parentId = node.parentId ?? parentConversationIdOf(row);
        const materialized = ensureChildBuildThread(scope, {
          id: row.id,
          folderId: repo.id,
          folderPath: repo.path,
          checkoutPath: node.rootThread?.checkoutPath ?? repo.path,
          worktreeMode: node.rootThread?.worktreeMode ?? "local",
          worktreeBranch: node.rootThread?.worktreeBranch,
          title: row.title || node.title,
          engine: (row.engine_id || undefined) as TerminalAgentId | undefined,
          parentThreadId: parentId,
          startedBy: parentId
            ? {
                conversationId: parentId,
                runId: row.started_by?.run_id,
                botId: row.started_by?.bot_id,
              }
            : undefined,
          deviceId: row.device_id || undefined,
        });
        if (repo.folded) updateLocalRepository(scope, repo.id, { folded: false });
        void loadServerTurns(row.id).catch(() => undefined);
        openThread(materialized);
      };
      if (node.serverConversation) {
        materializeServerChild(node.serverConversation);
        return;
      }
      if (node.liveAgent) {
        const matchingServer = serverConversations
          ? Object.values(serverConversations).find(
              (row) =>
                !row.archived_at &&
                (row.id === node.liveAgent!.id || row.active_run_id === node.liveAgent!.id),
            )
          : undefined;
        if (matchingServer) {
          materializeServerChild(matchingServer);
          return;
        }
        const registryMatch = useSessionRegistry.getState().findByRuntimeId(node.liveAgent.id);
        if (registryMatch) {
          const materialized = ensureChildBuildThread(scope, {
            id: registryMatch.sessionId,
            folderId: repo.id,
            folderPath: repo.path,
            checkoutPath: node.rootThread?.checkoutPath ?? repo.path,
            worktreeMode: node.rootThread?.worktreeMode ?? "local",
            worktreeBranch: node.rootThread?.worktreeBranch,
            title: node.title || registryMatch.agentName,
            engine: (registryMatch.provider || undefined) as TerminalAgentId | undefined,
            parentThreadId: node.parentId,
            startedBy: node.parentId
              ? { conversationId: node.parentId, runId: node.liveAgent.id }
              : undefined,
          });
          openThread(materialized);
          return;
        }
        const parentThread =
          (node.parentId
            ? getBuildThreadsState(scope).threads.find((t) => t.id === node.parentId)
            : undefined) ?? node.rootThread;
        if (parentThread) openThread(parentThread);
      }
    },
    [openThread, scope, serverConversations],
  );

  return { openThread, openChildNode };
}

/** Which chats show the agents they started. One that has no thread here is only folded for now. */
export function useThreadChildrenFold(scope: string) {
  const [foldedVirtualNodes, setFoldedVirtualNodes] = useState<ReadonlySet<string>>(
    () => new Set(),
  );

  const isThreadChildrenOpen = useCallback(
    (node: BuildSidebarThreadNode) =>
      node.thread ? !node.thread.childrenFolded : !foldedVirtualNodes.has(node.id),
    [foldedVirtualNodes],
  );

  const toggleThreadChildren = useCallback(
    (node: BuildSidebarThreadNode) => {
      if (node.thread) {
        toggleBuildThreadChildrenFold(scope, node.thread.id);
        return;
      }
      setFoldedVirtualNodes((current) => {
        const next = new Set(current);
        if (next.has(node.id)) next.delete(node.id);
        else next.add(node.id);
        return next;
      });
    },
    [scope],
  );

  return { isThreadChildrenOpen, toggleThreadChildren };
}
