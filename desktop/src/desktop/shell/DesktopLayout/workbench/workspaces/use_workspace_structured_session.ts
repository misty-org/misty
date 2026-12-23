import { useCallback, useEffect, useMemo } from "react";
import { turnIsOver } from "@misty/work/conversation/saved_turns";
import { turnsConversation } from "@misty/work/conversation/turns_conversation";
import { invoke } from "@/native/invoke";
import { aiSurfaceAPI } from "@/features/agents";
import { type ApprovalDecision, baseTurnItems, seedTurnItems } from "@/features/agents/transcript";
import type { AgentProfile } from "@/shared/schemas";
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
    async (text: string) => {
      // The agent is told what was said before, so the saved turns have to be here first.
      await ready();
      return runPrompt(
        {
          conversationId,
          workspaceId,
          title,
          folder,
          spaceId,
          account: viewerUserId,
          agentId: agentProfile.id,
          engine: engine || agentProfile.engine || "",
          registrySessionId,
        },
        text,
      );
    },
    [
      agentProfile.engine,
      agentProfile.id,
      conversationId,
      engine,
      folder,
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
      await invoke<void>(
        "engine_answer_approval",
        viewerUserId
          ? { runId, requestId, decision, byUser: viewerUserId }
          : { runId, requestId, decision },
      );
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
    [conversationId, registrySessionId, viewerUserId],
  );

  const steer = useCallback(
    async (text: string, queueItemId?: string): Promise<boolean> => {
      const currentActive =
        useWorkspaceStructuredSessionStore.getState().sessions[conversationId]?.activeRunId;
      const trimmed = text.trim();
      if (!currentActive || !trimmed) return false;
      const ok = await invoke<boolean>("engine_steer", {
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
    [conversationId, viewerUserId],
  );

  const stop = useCallback(async () => {
    const currentActive =
      useWorkspaceStructuredSessionStore.getState().sessions[conversationId]?.activeRunId;
    if (!currentActive) return;
    await aiSurfaceAPI.cancelInvocation(currentActive).catch(() => undefined);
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
  }, [conversationId, registrySessionId]);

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
    steer,
    stop,
    reorderQueue,
    editQueuedPrompt,
    cancelQueuedPrompt,
  };
}
