import { create } from "zustand";
import {
  turnIsOver,
  withSavedTurns,
  type ConversationTurn,
  type TurnStatus,
} from "@misty/work/conversation/saved_turns";
import type { OpenPage } from "@misty/work/runs/open_page";
import type { EngineRunFile } from "@/features/agents";
import type { StructuredRunDescriptor, StructuredRunEvent } from "@/features/agents/transcript";

export interface PersonalQueuedPrompt {
  id: string;
  text: string;
  files?: EngineRunFile[];
  /** Where the person was when they wrote it. */
  page?: OpenPage;
  ownerUserId: string;
  createdAt: number;
}

export type WorkspaceRunStatus = TurnStatus;

export type WorkspaceStructuredRun = ConversationTurn;

export interface WorkspaceStructuredSessionState {
  conversationId: string;
  runs: WorkspaceStructuredRun[];
  activeRunId: string | null;
  queue: PersonalQueuedPrompt[];
  error: string | null;
  /** Whether earlier turns are saved and not shown yet. */
  hasOlder?: boolean;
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
    opts?: {
      status?: WorkspaceRunStatus;
      clearActive?: boolean;
      error?: string | null;
      /** Milliseconds since 1970, for what happened before now. */
      at?: number | null;
    },
  ): void;
  recordStructuredEvent(conversationId: string, event: StructuredRunEvent): void;
  enqueuePrompt(
    conversationId: string,
    text: string,
    ownerUserId: string,
    files?: EngineRunFile[],
    page?: OpenPage,
  ): PersonalQueuedPrompt;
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
  popNextQueuedPrompt(
    conversationId: string,
    ownerUserId: string,
  ): PersonalQueuedPrompt | undefined;
  setError(conversationId: string, error: string | null): void;
  /**
   * Adds saved turns. A turn already here is replaced only when the saved copy is `newer`.
   * `live` also shows the last turn as working when it is not over.
   */
  showSaved(
    conversationId: string,
    turns: readonly ConversationTurn[],
    options?: { hasOlder?: boolean; newer?: boolean; live?: boolean },
  ): void;
  adoptConversation(fromConversationId: string, toConversationId: string): void;
  resetSession(conversationId: string): void;
  resetAll(): void;
}

/** How much of each run's reply has been shown, so a full message adds only what is new. */
export const runStreamedLength = new Map<string, number>();

export function makeSessionItemId(prefix: string): string {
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
      const timestamp = (opts?.at ? new Date(opts.at) : new Date()).toISOString();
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

    enqueuePrompt(conversationId, text, ownerUserId, files, page) {
      const item: PersonalQueuedPrompt = {
        id: makeSessionItemId("q"),
        text: text.trim(),
        ...(files?.length ? { files } : {}),
        ...(page ? { page } : {}),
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

    showSaved(conversationId, turns, { hasOlder, newer, live } = {}) {
      set((state) => {
        const current = state.sessions[conversationId] ?? emptySession(conversationId);
        const runs = newer
          ? withSavedTurns(current.runs, turns)
          : withSavedTurns(turns, current.runs);
        const last = runs.at(-1);
        const active = live ? last?.run.id : current.activeRunId;
        const activeTurn = runs.find((turn) => turn.run.id === active);
        return {
          sessions: {
            ...state.sessions,
            [conversationId]: {
              ...current,
              runs,
              activeRunId: activeTurn && !turnIsOver(activeTurn.status) ? activeTurn.run.id : null,
              hasOlder: hasOlder ?? current.hasOlder,
            },
          },
        };
      });
    },

    adoptConversation(fromConversationId, toConversationId) {
      if (!fromConversationId || !toConversationId || fromConversationId === toConversationId)
        return;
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
          const mergedRuns = withSavedTurns(
            target.runs,
            source.runs.filter((r) => !existingIds.has(r.run.id)),
          );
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
