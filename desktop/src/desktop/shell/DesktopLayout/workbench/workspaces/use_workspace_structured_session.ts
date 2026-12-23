import { useCallback, useEffect, useMemo } from "react";
import { turnIsOver } from "@misty/work/conversation/saved_turns";
import { turnsConversation } from "@misty/work/conversation/turns_conversation";
import { invoke } from "@/native/invoke";
import { aiSurfaceAPI, runOnEngine, watchTurnItems } from "@/features/agents";
import {
  buildStructuredTranscript,
  conversationIdFor,
  type ApprovalDecision,
  baseTurnItems,
  seedTurnItems,
} from "@/features/agents/transcript";
import type { AgentProfile } from "@/shared/schemas";
import { handleInvocationEvent, syncRegistryStatus } from "./session_events";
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

  const dispatchRun = useCallback(
    async (promptText: string): Promise<{ ok: boolean; error?: string }> => {
      const trimmed = promptText.trim();
      if (!trimmed) return { ok: false };
      // The agent is told what was said before, so the saved turns have to be here first.
      await ready();

      const store = useWorkspaceStructuredSessionStore.getState();
      const existing = store.sessions[conversationId];
      if (existing?.activeRunId) {
        store.enqueuePrompt(conversationId, trimmed, viewerUserId);
        return { ok: true };
      }

      const provisionalRunId = makeSessionItemId("wrun");
      let currentRunId = provisionalRunId;
      const history = (existing?.runs ?? [])
        .filter((r) => r.status === "completed")
        .map((r) => {
          const built = buildStructuredTranscript({
            sessionId: conversationId,
            title,
            viewerUserId,
            run: r.run,
            events: r.events,
          });
          const reply = built.conversation.messages.find((m) => m.role === "assistant")?.content;
          return {
            prompt: r.run.prompt,
            reply: reply || undefined,
            at: r.run.created_at ?? new Date().toISOString(),
          };
        });

      store.startRun(conversationId, {
        id: provisionalRunId,
        owner_user_id: viewerUserId,
        actor_kind: "human",
        session_id: conversationId,
        workspace_id: workspaceId,
        prompt: trimmed,
        created_at: new Date().toISOString(),
      });
      syncRegistryStatus(registrySessionId, "working", "");

      try {
        if (typeof watchTurnItems === "function") watchTurnItems();
      } catch {
        // Non-Tauri test environments may not support webview event listeners.
      }

      try {
        // UI keys can include colons or long runtime addresses. The native engine
        // uses the conversation ID as a single folder name. Preserve valid IDs.
        const nativeId = /^[A-Za-z0-9_-]{1,128}$/.test(conversationId)
          ? conversationId
          : await conversationIdFor(
              viewerUserId,
              JSON.stringify(["workspace", workspaceId, conversationId]),
            );
        const active =
          useWorkspaceStructuredSessionStore.getState().sessions[conversationId]?.activeRunId;
        if (active !== provisionalRunId) return { ok: false, error: "Stopped." };
        const result = await runOnEngine({
          prompt: trimmed,
          key: `workspace-${workspaceId}-${provisionalRunId}`,
          session: nativeId,
          conversationId: nativeId,
          workspaceFolder: folder || undefined,
          spaceId: spaceId || undefined,
          agent: { id: agentProfile.id, engine: engine || agentProfile.engine || "" },
          history: history.length ? history : undefined,
          onStarted: (startedRunId) => {
            if (startedRunId && startedRunId !== currentRunId) {
              store.rekeyRun(conversationId, currentRunId, startedRunId);
              currentRunId = startedRunId;
            }
            store.appendEvent(
              conversationId,
              currentRunId,
              "running",
              { provider: engine || agentProfile.engine || "claude" },
              { status: "running" },
            );
          },
          // Use the engine's replay-aware stream for both text and tool events.
          onEvent: (event) => {
            const active =
              useWorkspaceStructuredSessionStore.getState().sessions[conversationId]?.activeRunId;
            if (active !== currentRunId) return;
            handleInvocationEvent(
              conversationId,
              currentRunId,
              event,
              viewerUserId,
              registrySessionId,
            );
          },
        });

        runStreamedLength.delete(currentRunId);
        const latestRun = useWorkspaceStructuredSessionStore
          .getState()
          .sessions[conversationId]?.runs.find((r) => r.run.id === currentRunId);
        const alreadyTerminal =
          latestRun?.status === "completed" ||
          latestRun?.status === "failed" ||
          latestRun?.status === "canceled";

        if (result.error) {
          const canceled = result.error === "Stopped.";
          if (!alreadyTerminal) {
            store.appendEvent(
              conversationId,
              currentRunId,
              canceled ? "canceled" : "failed",
              canceled ? {} : { error: result.error },
              {
                status: canceled ? "canceled" : "failed",
                clearActive: true,
                error: canceled ? null : result.error,
              },
            );
          }
          syncRegistryStatus(
            registrySessionId,
            canceled ? "idle" : "needs_you",
            canceled ? "" : result.error,
          );
          return { ok: false, error: result.error };
        }

        if (!alreadyTerminal) {
          store.appendEvent(
            conversationId,
            currentRunId,
            "completed",
            { text: result.text },
            { status: "completed", clearActive: true, error: null },
          );
        }
        syncRegistryStatus(registrySessionId, "idle", "");

        // Automatically run the next personal queued prompt when the current run succeeds.
        const nextQueued = useWorkspaceStructuredSessionStore
          .getState()
          .popNextQueuedPrompt(conversationId, viewerUserId);
        if (nextQueued) {
          void dispatchRun(nextQueued.text);
        }
        return { ok: true };
      } catch (cause) {
        runStreamedLength.delete(currentRunId);
        const message = cause instanceof Error ? cause.message : String(cause);
        store.appendEvent(
          conversationId,
          currentRunId,
          "failed",
          { error: message },
          { status: "failed", clearActive: true, error: message },
        );
        syncRegistryStatus(registrySessionId, "needs_you", message);
        return { ok: false, error: message };
      }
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
    sendPrompt: dispatchRun,
    answerApproval,
    steer,
    stop,
    reorderQueue,
    editQueuedPrompt,
    cancelQueuedPrompt,
  };
}
