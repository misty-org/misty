import { useCallback, useEffect, useMemo } from "react";
import { invoke } from "@/native/invoke";
import { aiSurfaceAPI, runOnEngine, watchTurnItems } from "@/features/agents";
import {
  type GlobalAiConversation,
  type GlobalAiMessage,
  buildStructuredTranscript,
  type StructuredApprovalRecord,
  type AiInvocationEvent,
  conversationIdFor,
  type ApprovalDecision,
  type EngineOutput,
  baseTurnItems,
  seedTurnItems,
} from "@/features/agents/transcript";
import { useSessionRegistry, type UnifiedSessionStatus } from "@/features/sessions";
import type { AgentProfile } from "@/shared/schemas";
import {
  makeSessionItemId,
  runStreamedLength,
  useWorkspaceStructuredSessionStore,
} from "./workspace_structured_session_store";

function syncRegistryStatus(
  registrySessionId: string | undefined,
  status: UnifiedSessionStatus,
  detail?: string,
) {
  if (!registrySessionId) return;
  const reg = useSessionRegistry.getState();
  if (typeof reg?.updateStatus === "function") {
    reg.updateStatus(registrySessionId, status, detail);
  }
}

function handleEngineOutput(
  conversationId: string,
  runId: string,
  output: EngineOutput,
  viewerUserId: string,
  registrySessionId?: string,
) {
  const store = useWorkspaceStructuredSessionStore.getState();
  if (output.type === "item_upserted") {
    const item = output.data;
    if (item.type === "approval_request") {
      if (!item.answer) {
        store.appendEvent(
          conversationId,
          runId,
          "approval_request",
          {
            approval_id: item.requestId,
            tool: item.kind,
            summary: item.prompt,
            owner_user_id: viewerUserId,
          },
          { status: "needs_you" },
        );
        syncRegistryStatus(registrySessionId, "needs_you", item.prompt);
      } else {
        store.appendEvent(
          conversationId,
          runId,
          "approval_decision",
          {
            approval_id: item.requestId,
            decision: item.answer.decision,
            actor_user_id: item.answer.byUser ?? viewerUserId,
          },
          { status: "running" },
        );
        syncRegistryStatus(registrySessionId, "working", "");
      }
    } else if (item.type === "tool") {
      const outputObj = item.output as { isError?: boolean; content?: unknown } | undefined;
      store.appendEvent(
        conversationId,
        runId,
        "tool_call",
        {
          item_id: item.id,
          tool: item.name,
          arguments: item.input,
          status: item.status,
          result: item.status === "failed" ? undefined : item.output,
          error:
            item.status === "failed"
              ? typeof outputObj?.content === "string"
                ? outputObj.content
                : "Tool failed"
              : undefined,
        },
        { status: "running" },
      );
    } else if (item.type === "reasoning" && item.text) {
      store.appendEvent(
        conversationId,
        runId,
        "reasoning_delta",
        { text: item.text },
        { status: "running" },
      );
    }
  } else if (output.type === "item_delta") {
    if (output.data.field === "reasoning" && output.data.chunk) {
      store.appendEvent(
        conversationId,
        runId,
        "reasoning_delta",
        { delta: output.data.chunk },
        { status: "running" },
      );
    }
  }
}

function handleInvocationEvent(
  conversationId: string,
  runId: string,
  event: AiInvocationEvent,
  viewerUserId: string,
  registrySessionId?: string,
) {
  const store = useWorkspaceStructuredSessionStore.getState();
  switch (event.type) {
    case "invocation.started": {
      store.appendEvent(conversationId, runId, "running", {}, { status: "running" });
      syncRegistryStatus(registrySessionId, "working", "");
      break;
    }
    case "response.delta": {
      if (event.delta) {
        const prevLen = runStreamedLength.get(runId) ?? 0;
        runStreamedLength.set(runId, prevLen + event.delta.length);
        store.appendEvent(
          conversationId,
          runId,
          "text_delta",
          { delta: event.delta },
          { status: "running" },
        );
      }
      break;
    }
    case "assistant.message": {
      if (event.text) {
        const prevLen = runStreamedLength.get(runId) ?? 0;
        if (event.text.length > prevLen) {
          const delta = event.text.slice(prevLen);
          runStreamedLength.set(runId, event.text.length);
          store.appendEvent(conversationId, runId, "text_delta", { delta }, { status: "running" });
        }
      }
      break;
    }
    case "tool.completed":
    case "tool.failed": {
      store.appendEvent(conversationId, runId, "tool_call", {
        item_id: event.toolCallId,
        tool: event.toolName,
        arguments: event.args,
        result: event.result,
        error: event.type === "tool.failed" ? (event.error ?? "Tool failed") : undefined,
      });
      break;
    }
    case "engine.items": {
      handleEngineOutput(conversationId, runId, event.output, viewerUserId, registrySessionId);
      break;
    }
    case "invocation.completed": {
      runStreamedLength.delete(runId);
      store.appendEvent(
        conversationId,
        runId,
        "completed",
        { model: event.model },
        { status: "completed", clearActive: true },
      );
      syncRegistryStatus(registrySessionId, "idle", "");
      break;
    }
    case "invocation.failed": {
      runStreamedLength.delete(runId);
      store.appendEvent(
        conversationId,
        runId,
        "failed",
        { error: event.error },
        { status: "failed", clearActive: true, error: event.error },
      );
      syncRegistryStatus(registrySessionId, "needs_you", event.error);
      break;
    }
    case "invocation.canceled": {
      runStreamedLength.delete(runId);
      store.appendEvent(
        conversationId,
        runId,
        "canceled",
        {},
        { status: "canceled", clearActive: true },
      );
      syncRegistryStatus(registrySessionId, "idle", "");
      break;
    }
    default:
      break;
  }
}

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
}: UseWorkspaceStructuredSessionOptions) {
  const session = useWorkspaceStructuredSessionStore((s) => s.sessions[conversationId]);
  const runs = useMemo(() => session?.runs ?? [], [session?.runs]);
  const activeRunId = session?.activeRunId ?? null;
  const error = session?.error ?? null;
  const personalQueue = useMemo(
    () => (session?.queue ?? []).filter((item) => item.ownerUserId === viewerUserId),
    [session?.queue, viewerUserId],
  );

  // Build normalized structured transcript across all runs in this session using D03's adapter.
  const adapted = useMemo(() => {
    const perRun = runs.map((entry) => ({
      entry,
      result: buildStructuredTranscript({
        sessionId: conversationId,
        title,
        viewerUserId,
        promptAuthor: {
          id: viewerUserId,
          name: viewerName,
          role: "human",
        },
        run: entry.run,
        events: entry.events,
        defaultAssistant: {
          id: agentProfile.id,
          name: agentLabel,
          role: "agent",
          engine: engine || agentProfile.engine || "claude",
        },
      }),
    }));

    const messages: GlobalAiMessage[] = [];
    const approvals: StructuredApprovalRecord[] = [];
    for (const item of perRun) {
      messages.push(...item.result.conversation.messages);
      approvals.push(...item.result.approvals);
    }

    const firstCreated = perRun[0]?.result.conversation.createdAt ?? new Date(0).toISOString();
    const lastUpdated = perRun[perRun.length - 1]?.result.conversation.updatedAt ?? firstCreated;

    const conversation: GlobalAiConversation | undefined = messages.length
      ? {
          id: conversationId,
          agentId: agentProfile.id,
          title,
          createdAt: firstCreated,
          updatedAt: lastUpdated,
          messages,
          remote: true,
        }
      : undefined;

    return {
      perRun,
      conversation,
      approvals,
      pendingApprovals: approvals.filter((a) => a.status === "pending"),
    };
  }, [
    agentLabel,
    agentProfile.engine,
    agentProfile.id,
    conversationId,
    engine,
    runs,
    title,
    viewerName,
    viewerUserId,
  ]);

  // Keep useTurnItemsStore in sync so AgentConversationTranscript / AgentMessage renders
  // rich tool calls, reasoning, diffs, and inline EngineAsks approval cards.
  useEffect(() => {
    for (const { entry, result } of adapted.perRun) {
      if (!result.turnItems.length) continue;
      if (entry.status === "running" || entry.status === "needs_you") {
        baseTurnItems(entry.run.id, result.turnItems);
      } else {
        seedTurnItems(entry.run.id, result.turnItems);
      }
    }
  }, [adapted.perRun]);

  const dispatchRun = useCallback(
    async (promptText: string): Promise<{ ok: boolean; error?: string }> => {
      const trimmed = promptText.trim();
      if (!trimmed) return { ok: false };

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
    sendPrompt: dispatchRun,
    answerApproval,
    steer,
    stop,
    reorderQueue,
    editQueuedPrompt,
    cancelQueuedPrompt,
  };
}
