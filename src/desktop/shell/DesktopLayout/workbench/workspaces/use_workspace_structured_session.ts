import { useCallback, useEffect, useMemo } from "react";
import { create } from "zustand";
import { invoke } from "@/native/invoke";
import { aiSurfaceAPI, runOnEngine, watchTurnItems } from "@/features/agents";
import type {
  GlobalAiConversation,
  GlobalAiMessage,
} from "@/features/agents/conversations/state/conversation_types";
import {
  buildStructuredTranscript,
  type StructuredApprovalRecord,
  type StructuredRunDescriptor,
  type StructuredRunEvent,
} from "@/features/agents/conversations/view/structured_transcript_adapter";
import type { AiInvocationEvent } from "@/features/agents/runs/invocations/invocation_types";
import { conversationIdFor } from "@/features/agents/runs/local-run/run_identity";
import type { ApprovalDecision, EngineOutput } from "@/features/agents/turns/turn_item_types";
import { baseTurnItems, seedTurnItems } from "@/features/agents/turns/turn_items_store";
import { useSessionRegistry, type UnifiedSessionStatus } from "@/features/sessions";
import type { AgentProfile } from "@/shared/schemas";

export interface PersonalQueuedPrompt {
  id: string;
  text: string;
  ownerUserId: string;
  createdAt: number;
}

export type WorkspaceRunStatus = "running" | "needs_you" | "completed" | "failed" | "canceled";

export interface WorkspaceStructuredRun {
  run: StructuredRunDescriptor;
  events: StructuredRunEvent[];
  nextSeq: number;
  status: WorkspaceRunStatus;
}

export interface WorkspaceStructuredSessionState {
  conversationId: string;
  runs: WorkspaceStructuredRun[];
  activeRunId: string | null;
  queue: PersonalQueuedPrompt[];
  error: string | null;
}

interface WorkspaceStructuredSessionStore {
  sessions: Record<string, WorkspaceStructuredSessionState>;
  ensureSession(conversationId: string): WorkspaceStructuredSessionState;
  startRun(conversationId: string, run: StructuredRunDescriptor): void;
  rekeyRun(conversationId: string, fromRunId: string, toRunId: string): void;
  appendEvent(
    conversationId: string,
    runId: string,
    kind: string,
    payload: Record<string, unknown>,
    opts?: { status?: WorkspaceRunStatus; clearActive?: boolean; error?: string | null },
  ): void;
  recordStructuredEvent(conversationId: string, event: StructuredRunEvent): void;
  enqueuePrompt(conversationId: string, text: string, ownerUserId: string): PersonalQueuedPrompt;
  reorderQueue(
    conversationId: string,
    itemId: string,
    targetIndex: number,
    ownerUserId: string,
  ): void;
  editQueuedPrompt(
    conversationId: string,
    itemId: string,
    nextText: string,
    ownerUserId: string,
  ): void;
  cancelQueuedPrompt(conversationId: string, itemId: string, ownerUserId: string): void;
  popNextQueuedPrompt(conversationId: string, ownerUserId: string): PersonalQueuedPrompt | undefined;
  setError(conversationId: string, error: string | null): void;
  adoptConversation(fromConversationId: string, toConversationId: string): void;
  resetSession(conversationId: string): void;
  resetAll(): void;
}

const runStreamedLength = new Map<string, number>();

function makeId(prefix: string): string {
  if (typeof crypto !== "undefined" && typeof crypto.randomUUID === "function") {
    return `${prefix}_${crypto.randomUUID()}`;
  }
  return `${prefix}_${Date.now()}_${Math.random().toString(36).slice(2, 10)}`;
}

function emptySession(conversationId: string): WorkspaceStructuredSessionState {
  return {
    conversationId,
    runs: [],
    activeRunId: null,
    queue: [],
    error: null,
  };
}

export const useWorkspaceStructuredSessionStore = create<WorkspaceStructuredSessionStore>(
  (set, get) => ({
    sessions: {},

    ensureSession(conversationId) {
      const existing = get().sessions[conversationId];
      if (existing) return existing;
      const created = emptySession(conversationId);
      set((state) => ({
        sessions: { ...state.sessions, [conversationId]: created },
      }));
      return created;
    },

    startRun(conversationId, run) {
      const nowIso = run.created_at ?? new Date().toISOString();
      const acceptedEvent: StructuredRunEvent = {
        run_id: run.id,
        seq: 1,
        kind: "accepted",
        timestamp: nowIso,
        payload: {},
      };
      const entry: WorkspaceStructuredRun = {
        run: { ...run, created_at: nowIso },
        events: [acceptedEvent],
        nextSeq: 2,
        status: "running",
      };
      set((state) => {
        const current = state.sessions[conversationId] ?? emptySession(conversationId);
        return {
          sessions: {
            ...state.sessions,
            [conversationId]: {
              ...current,
              runs: [...current.runs, entry],
              activeRunId: run.id,
              error: null,
            },
          },
        };
      });
    },

    rekeyRun(conversationId, fromRunId, toRunId) {
      if (!fromRunId || !toRunId || fromRunId === toRunId) return;
      set((state) => {
        const current = state.sessions[conversationId];
        if (!current) return state;
        const runs = current.runs.map((entry) =>
          entry.run.id === fromRunId
            ? {
                ...entry,
                run: { ...entry.run, id: toRunId },
                events: entry.events.map((ev) => ({ ...ev, run_id: toRunId })),
              }
            : entry,
        );
        return {
          sessions: {
            ...state.sessions,
            [conversationId]: {
              ...current,
              runs,
              activeRunId: current.activeRunId === fromRunId ? toRunId : current.activeRunId,
            },
          },
        };
      });
    },

    appendEvent(conversationId, runId, kind, payload, opts) {
      const timestamp = new Date().toISOString();
      set((state) => {
        const current = state.sessions[conversationId];
        if (!current) return state;
        let matched = false;
        const runs = current.runs.map((entry) => {
          if (entry.run.id !== runId) return entry;
          matched = true;
          const event: StructuredRunEvent = {
            run_id: runId,
            seq: entry.nextSeq,
            kind,
            timestamp,
            payload,
          };
          return {
            ...entry,
            events: [...entry.events, event],
            nextSeq: entry.nextSeq + 1,
            status: opts?.status ?? entry.status,
          };
        });
        if (!matched) return state;
        return {
          sessions: {
            ...state.sessions,
            [conversationId]: {
              ...current,
              runs,
              activeRunId:
                opts?.clearActive && current.activeRunId === runId ? null : current.activeRunId,
              error: opts?.error !== undefined ? opts.error : current.error,
            },
          },
        };
      });
    },

    recordStructuredEvent(conversationId, event) {
      set((state) => {
        const current = state.sessions[conversationId];
        if (!current) return state;
        let matched = false;
        const nextStatus: WorkspaceRunStatus | undefined =
          event.kind === "approval_request"
            ? "needs_you"
            : event.kind === "approval_decision" ||
                event.kind === "running" ||
                event.kind === "text_delta"
              ? "running"
              : event.kind === "completed"
                ? "completed"
                : event.kind === "failed"
                  ? "failed"
                  : event.kind === "canceled"
                    ? "canceled"
                    : undefined;
        const isTerminal =
          event.kind === "completed" || event.kind === "failed" || event.kind === "canceled";
        const runs = current.runs.map((entry) => {
          if (entry.run.id !== event.run_id) return entry;
          matched = true;
          return {
            ...entry,
            events: [...entry.events, event],
            nextSeq: Math.max(entry.nextSeq, event.seq + 1),
            status: nextStatus ?? entry.status,
          };
        });
        if (!matched) return state;
        return {
          sessions: {
            ...state.sessions,
            [conversationId]: {
              ...current,
              runs,
              activeRunId:
                isTerminal && current.activeRunId === event.run_id ? null : current.activeRunId,
            },
          },
        };
      });
    },

    enqueuePrompt(conversationId, text, ownerUserId) {
      const item: PersonalQueuedPrompt = {
        id: makeId("q"),
        text: text.trim(),
        ownerUserId,
        createdAt: Date.now(),
      };
      set((state) => {
        const current = state.sessions[conversationId] ?? emptySession(conversationId);
        return {
          sessions: {
            ...state.sessions,
            [conversationId]: {
              ...current,
              queue: [...current.queue, item],
            },
          },
        };
      });
      return item;
    },

    reorderQueue(conversationId, itemId, targetIndex, ownerUserId) {
      set((state) => {
        const current = state.sessions[conversationId];
        if (!current) return state;
        const from = current.queue.findIndex(
          (item) => item.id === itemId && item.ownerUserId === ownerUserId,
        );
        if (from < 0) return state;
        const clamped = Math.max(0, Math.min(current.queue.length - 1, targetIndex));
        if (from === clamped) return state;
        const next = [...current.queue];
        const [moved] = next.splice(from, 1);
        if (!moved) return state;
        next.splice(clamped, 0, moved);
        return {
          sessions: {
            ...state.sessions,
            [conversationId]: { ...current, queue: next },
          },
        };
      });
    },

    editQueuedPrompt(conversationId, itemId, nextText, ownerUserId) {
      const trimmed = nextText.trim();
      if (!trimmed) return;
      set((state) => {
        const current = state.sessions[conversationId];
        if (!current) return state;
        const queue = current.queue.map((item) =>
          item.id === itemId && item.ownerUserId === ownerUserId
            ? { ...item, text: trimmed }
            : item,
        );
        return {
          sessions: {
            ...state.sessions,
            [conversationId]: { ...current, queue },
          },
        };
      });
    },

    cancelQueuedPrompt(conversationId, itemId, ownerUserId) {
      set((state) => {
        const current = state.sessions[conversationId];
        if (!current) return state;
        const queue = current.queue.filter(
          (item) => !(item.id === itemId && item.ownerUserId === ownerUserId),
        );
        return {
          sessions: {
            ...state.sessions,
            [conversationId]: { ...current, queue },
          },
        };
      });
    },

    popNextQueuedPrompt(conversationId, ownerUserId) {
      const current = get().sessions[conversationId];
      if (!current) return undefined;
      const idx = current.queue.findIndex((item) => item.ownerUserId === ownerUserId);
      if (idx < 0) return undefined;
      const [item] = current.queue.slice(idx, idx + 1);
      if (!item) return undefined;
      set((state) => {
        const latest = state.sessions[conversationId];
        if (!latest) return state;
        return {
          sessions: {
            ...state.sessions,
            [conversationId]: {
              ...latest,
              queue: latest.queue.filter((q) => q.id !== item.id),
            },
          },
        };
      });
      return item;
    },

    setError(conversationId, error) {
      set((state) => {
        const current = state.sessions[conversationId] ?? emptySession(conversationId);
        return {
          sessions: {
            ...state.sessions,
            [conversationId]: { ...current, error },
          },
        };
      });
    },

    adoptConversation(fromConversationId, toConversationId) {
      if (!fromConversationId || !toConversationId || fromConversationId === toConversationId) return;
      set((state) => {
        const source = state.sessions[fromConversationId];
        if (!source) return state;
        const target = state.sessions[toConversationId];
        const next = { ...state.sessions };
        delete next[fromConversationId];
        if (!target) {
          next[toConversationId] = {
            ...source,
            conversationId: toConversationId,
          };
        } else {
          const existingIds = new Set(target.runs.map((r) => r.run.id));
          const mergedRuns = [
            ...source.runs.filter((r) => !existingIds.has(r.run.id)),
            ...target.runs,
          ];
          const existingQueueIds = new Set(target.queue.map((q) => q.id));
          const mergedQueue = [
            ...source.queue.filter((q) => !existingQueueIds.has(q.id)),
            ...target.queue,
          ];
          next[toConversationId] = {
            ...target,
            runs: mergedRuns,
            activeRunId: target.activeRunId ?? source.activeRunId,
            queue: mergedQueue,
            error: target.error ?? source.error,
          };
        }
        return { sessions: next };
      });
    },

    resetSession(conversationId) {
      const current = get().sessions[conversationId];
      if (current?.activeRunId) runStreamedLength.delete(current.activeRunId);
      set((state) => {
        const next = { ...state.sessions };
        delete next[conversationId];
        return { sessions: next };
      });
    },

    resetAll() {
      runStreamedLength.clear();
      set({ sessions: {} });
    },
  }),
);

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
          store.appendEvent(
            conversationId,
            runId,
            "text_delta",
            { delta },
            { status: "running" },
          );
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
  const runs = session?.runs ?? [];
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
    const lastUpdated =
      perRun[perRun.length - 1]?.result.conversation.updatedAt ?? firstCreated;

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
  }, [agentLabel, agentProfile.engine, agentProfile.id, conversationId, engine, runs, title, viewerName, viewerUserId]);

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

      const provisionalRunId = makeId("wrun");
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
        const active = useWorkspaceStructuredSessionStore.getState().sessions[conversationId]?.activeRunId;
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
            const active = useWorkspaceStructuredSessionStore.getState().sessions[conversationId]?.activeRunId;
            if (active !== currentRunId) return;
            handleInvocationEvent(conversationId, currentRunId, event, viewerUserId, registrySessionId);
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
        messageId: makeId("steer"),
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
