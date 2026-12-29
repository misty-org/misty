import { useCallback, useEffect, useMemo } from "react";
import type { OpenPage } from "@misty/work/runs/open_page";
import { turnIsOver } from "@misty/work/conversation/saved_turns";
import { turnsConversation } from "@misty/work/conversation/turns_conversation";
import { stopRunFamily } from "@misty/work/runs/owner_runs";
import { notify } from "@misty/ui";
import { apiRequest } from "@/api/client/request";
import { invoke } from "@/native/invoke";
import { parseRemoteFolder } from "@misty/work/project/remote_folder";
import { aiSurfaceAPI, type EngineRunFile } from "@/features/agents";
import {
  answerHere,
  type ApprovalDecision,
  baseTurnItems,
  seedTurnItems,
} from "@/features/agents/transcript";
import type { AgentProfile } from "@/shared/schemas";
import { failureText } from "@/desktop/shell/DesktopLayout/workbench/worktrees";
import { questionsElsewhere } from "./elsewhere/answers_elsewhere";
import { answerElsewhere, steerElsewhere, stopElsewhere } from "./elsewhere/run_elsewhere";
import { runPrompt } from "./run_prompt";
import { syncRegistryStatus } from "./session_events";
import { useSavedSession, type SavedIn } from "./use_saved_session";
import {
  makeSessionItemId,
  runStreamedLength,
  useWorkspaceStructuredSessionStore,
} from "./workspace_structured_session_store";

export interface UseWorkspaceStructuredSessionOptions {
  conversationId: string;
  workspaceId: string;
  title: string;
  folder?: string;
  spaceId?: string;
  viewerUserId: string;
  viewerName?: string;
  agentProfile: AgentProfile;
  agentLabel: string;
  engine?: string;
  registrySessionId?: string;
  /** The name the conversation was given, when it has one. */
  conversationName?: string;
  /** Where its earlier turns are. */
  savedIn?: SavedIn;
  /** Reads the page the person has open beside this chat, for the message they send now. */
  readPage?: () => Promise<OpenPage | undefined>;
}

export function useWorkspaceStructuredSession({
  conversationId,
  workspaceId,
  title,
  folder,
  spaceId,
  viewerUserId,
  viewerName = "You",
  agentProfile,
  agentLabel,
  engine,
  registrySessionId,
  conversationName,
  savedIn = "here",
  readPage,
}: UseWorkspaceStructuredSessionOptions) {
  const session = useWorkspaceStructuredSessionStore((s) => s.sessions[conversationId]);
  const runs = useMemo(() => session?.runs ?? [], [session?.runs]);
  const activeRunId = session?.activeRunId ?? null;
  const error = session?.error ?? null;
  const personalQueue = useMemo(
    () => (session?.queue ?? []).filter((item) => item.ownerUserId === viewerUserId),
    [session?.queue, viewerUserId],
  );

  const agentEngine = engine || agentProfile.engine || "claude";
  // The computer the folder is on runs the agent, so that one is told what the person decides.
  const elsewhere = Boolean(parseRemoteFolder(folder));
  const adapted = useMemo(
    () =>
      turnsConversation({
        conversationId,
        title,
        viewer: { id: viewerUserId, name: viewerName },
        agent: { id: agentProfile.id, name: agentLabel, engine: agentEngine },
        turns: runs,
      }),
    [
      agentEngine,
      agentLabel,
      agentProfile.id,
      conversationId,
      runs,
      title,
      viewerName,
      viewerUserId,
    ],
  );

  const saved = useSavedSession({
    account: viewerUserId,
    conversationId,
    workspaceId,
    folder,
    engine: agentEngine,
    agentLabel,
    name: conversationName,
    savedIn,
  });
  const { ready } = saved;

  // Keep useTurnItemsStore in sync so AgentConversationTranscript / AgentMessage renders
  // rich tool calls, reasoning, diffs, and inline EngineAsks approval cards.
  useEffect(() => {
    for (const { turn, result } of adapted.perTurn) {
      if (!result.turnItems.length) continue;
      if (turnIsOver(turn.status)) seedTurnItems(turn.run.id, result.turnItems);
      else baseTurnItems(turn.run.id, result.turnItems);
    }
  }, [adapted.perTurn]);

  const sendPrompt = useCallback(
    async (
      text: string,
      files?: EngineRunFile[],
      override?: { folder?: string; engine?: string; title?: string },
    ) => {
      // The agent is told what was said before, so the saved turns have to be here first.
      const [page] = await Promise.all([readPage?.(), ready()]);
      return runPrompt(
        {
          conversationId,
          workspaceId,
          title: override?.title ?? title,
          folder: override?.folder ?? folder,
          spaceId,
          account: viewerUserId,
          agentId: agentProfile.id,
          engine: override?.engine || engine || agentProfile.engine || "",
          registrySessionId,
        },
        text,
        { files, page },
      );
    },
    [
      agentProfile.engine,
      agentProfile.id,
      conversationId,
      engine,
      folder,
      readPage,
      ready,
      registrySessionId,
      spaceId,
      title,
      viewerUserId,
      workspaceId,
    ],
  );

  const answerApproval = useCallback(
    async (runId: string, requestId: string, decision: ApprovalDecision) => {
      if (elsewhere)
        await answerElsewhere(runId, requestId, { kind: "approval", answer: decision });
      else await answerHere(runId, requestId, decision, viewerUserId || undefined);
      useWorkspaceStructuredSessionStore.getState().appendEvent(
        conversationId,
        runId,
        "approval_decision",
        {
          approval_id: requestId,
          decision: decision.decision,
          actor_user_id: viewerUserId,
        },
        { status: "running" },
      );
      syncRegistryStatus(registrySessionId, "working", "");
    },
    [conversationId, elsewhere, registrySessionId, viewerUserId],
  );
  const questions = useMemo(
    () => (elsewhere ? questionsElsewhere(agentEngine) : undefined),
    [agentEngine, elsewhere],
  );

  const steer = useCallback(
    async (text: string, queueItemId?: string): Promise<boolean> => {
      const currentActive =
        useWorkspaceStructuredSessionStore.getState().sessions[conversationId]?.activeRunId;
      const trimmed = text.trim();
      if (!currentActive || !trimmed) return false;
      const ok = elsewhere
        ? // Trying the same message again never says it twice.
          await steerElsewhere(
            currentActive,
            trimmed,
            queueItemId ? `steer_${queueItemId}` : makeSessionItemId("steer"),
          ).then(
            () => true,
            (error: unknown) => {
              notify({ tone: "error", message: failureText(error) });
              return false;
            },
          )
        : await invoke<boolean>("engine_steer", {
            runId: currentActive,
            text: trimmed,
            messageId: makeSessionItemId("steer"),
          }).catch(() => false);
      if (ok && queueItemId) {
        useWorkspaceStructuredSessionStore
          .getState()
          .cancelQueuedPrompt(conversationId, queueItemId, viewerUserId);
      }
      return Boolean(ok);
    },
    [conversationId, elsewhere, viewerUserId],
  );

  const stop = useCallback(async () => {
    const currentActive =
      useWorkspaceStructuredSessionStore.getState().sessions[conversationId]?.activeRunId;
    if (!currentActive) return;
    void stopRunFamily(apiRequest, currentActive).catch(() => undefined);
    if (elsewhere) {
      try {
        await stopElsewhere(currentActive);
      } catch (error) {
        // It may still be working there, so it isn't shown as stopped.
        notify({ tone: "error", message: failureText(error) });
        return;
      }
      const now = useWorkspaceStructuredSessionStore.getState().sessions[conversationId];
      if (now?.activeRunId !== currentActive) return;
    } else await aiSurfaceAPI.cancelInvocation(currentActive).catch(() => undefined);
    runStreamedLength.delete(currentActive);
    useWorkspaceStructuredSessionStore
      .getState()
      .appendEvent(
        conversationId,
        currentActive,
        "canceled",
        {},
        { status: "canceled", clearActive: true },
      );
    syncRegistryStatus(registrySessionId, "idle", "");
  }, [conversationId, elsewhere, registrySessionId]);

  const reorderQueue = useCallback(
    (itemId: string, targetIndex: number) => {
      useWorkspaceStructuredSessionStore
        .getState()
        .reorderQueue(conversationId, itemId, targetIndex, viewerUserId);
    },
    [conversationId, viewerUserId],
  );

  const editQueuedPrompt = useCallback(
    (itemId: string, nextText: string) => {
      useWorkspaceStructuredSessionStore
        .getState()
        .editQueuedPrompt(conversationId, itemId, nextText, viewerUserId);
    },
    [conversationId, viewerUserId],
  );

  const cancelQueuedPrompt = useCallback(
    (itemId: string) => {
      useWorkspaceStructuredSessionStore
        .getState()
        .cancelQueuedPrompt(conversationId, itemId, viewerUserId);
    },
    [conversationId, viewerUserId],
  );

  const working = Boolean(activeRunId);

  return {
    conversation: adapted.conversation,
    approvals: adapted.approvals,
    pendingApprovals: adapted.pendingApprovals,
    runs,
    activeRunId,
    working,
    error,
    queue: personalQueue,
    hasOlder: session?.hasOlder ?? false,
    loadOlder: saved.loadOlder,
    loading: saved.loading,
    problem: saved.problem,
    reload: saved.reload,
    sendPrompt,
    answerApproval,
    questions,
    steer,
    stop,
    reorderQueue,
    editQueuedPrompt,
    cancelQueuedPrompt,
  };
}
