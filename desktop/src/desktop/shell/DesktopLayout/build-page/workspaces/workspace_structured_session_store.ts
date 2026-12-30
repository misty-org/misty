import { create } from "zustand";
import {
  turnIsOver,
  withSavedTurns,
  type ConversationTurn,
  type TurnStatus,
} from "@misty/work/conversation/saved_turns";
import type { OpenPage } from "@misty/work/runs/open_page";
import { accountResets } from "@/features/account/account_seams";
import type { EngineRunFile } from "@/features/agents";
import type { StructuredRunDescriptor, StructuredRunEvent } from "@/features/agents/transcript";
import { createDeviceSetting } from "@/shared/lib/device_setting";
import {
  sanitizePersistedSettings,
  type QueuedTurnSettings,
  type SettingChange,
} from "./queued_prompt_settings";

export type { QueuedTurnSettings, SettingChange };

export type QueuedDeliveryState = "queued" | "next" | "steering" | "sending" | "after_turn";

/** A file of a waiting message. This computer's queue keeps what is in it, so only its name may be here. */
export type QueuedFile = Omit<EngineRunFile, "dataUrl"> & { dataUrl?: string };

export interface PersonalQueuedPrompt {
  id: string;
  text: string;
  /** Its place in this computer's queue, which keeps it. Without one it waits in this window. */
  position?: number;
  files?: QueuedFile[];
  /** Where the person was when they wrote it. */
  page?: OpenPage;
  ownerUserId: string;
  createdAt: number;
  /** Current delivery lifecycle state for this queued item. */
  deliveryState?: QueuedDeliveryState;
  /** Desired settings snapshot captured when this message was queued. */
  settings?: QueuedTurnSettings;
  /** Optional non-fatal note when steering falls back to after-turn delivery. */
  statusNote?: string;
}

export interface PendingSettingsWarning {
  id: string;
  conversationId: string;
  prompt: string;
  files?: QueuedFile[];
  page?: OpenPage;
  /** Present when triggered by steering an already-queued item. */
  queueItemId?: string;
  /** Whether the user intended to queue or steer immediately. */
  intent: "queue" | "steer";
  fromSettings: QueuedTurnSettings;
  toSettings: QueuedTurnSettings;
  changes: SettingChange[];
  onEndTurnAndSend(): Promise<void>;
  onKeepQueued(): void;
  onCancel(): void;
  /** Optional callback to restore cleared composer draft and files when canceled. */
  onRestoreDraft?: () => void;
}

export type WorkspaceRunStatus = TurnStatus;

export type WorkspaceStructuredRun = ConversationTurn;

export interface WorkspaceStructuredSessionState {
  conversationId: string;
  runs: WorkspaceStructuredRun[];
  activeRunId: string | null;
  /** Settings snapshot of the currently running turn, used to detect mid-turn changes. */
  activeTurnSettings?: QueuedTurnSettings | null;
  queue: PersonalQueuedPrompt[];
  /** Active warning when a queued/steered message changes agent, model, effort, or mode. */
  pendingSettingsWarning?: PendingSettingsWarning | null;
  /** Incrementally tracked count of unanswered approval requests on the active run. */
  pendingApprovals?: number;
  error: string | null;
  /** Whether earlier turns are saved and not shown yet. */
  hasOlder?: boolean;
}

export function sessionNeedsApproval(live: WorkspaceStructuredSessionState): boolean {
  if (!live.activeRunId) return false;
  if (typeof live.pendingApprovals === "number") return live.pendingApprovals > 0;
  const activeRun = live.runs.find((item) => item.run.id === live.activeRunId);
  if (!activeRun) return false;
  let pending = 0;
  for (const event of activeRun.events) {
    if (event.kind === "approval_request") pending += 1;
    else if (event.kind === "approval_decision") pending -= 1;
  }
  return pending > 0;
}

interface WorkspaceStructuredSessionStore {
  sessions: Record<string, WorkspaceStructuredSessionState>;
  ensureSession(conversationId: string): WorkspaceStructuredSessionState;
  startRun(
    conversationId: string,
    run: StructuredRunDescriptor,
    turnSettings?: QueuedTurnSettings | null,
  ): void;
  setActiveTurnSettings(conversationId: string, settings: QueuedTurnSettings | null): void;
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
    files?: QueuedFile[],
    page?: OpenPage,
    opts?: {
      deliveryState?: QueuedDeliveryState;
      settings?: QueuedTurnSettings;
      statusNote?: string;
    },
  ): PersonalQueuedPrompt;
  /** Shows what waits in this computer's queue. `all` also takes out what isn't there anymore. */
  showWaiting(
    conversationId: string,
    waiting: readonly PersonalQueuedPrompt[],
    options?: { all?: boolean },
  ): void;
  /** Takes out a turn that didn't begin after all. */
  dropRun(conversationId: string, runId: string): void;
  setQueuedDeliveryState(
    conversationId: string,
    itemId: string,
    deliveryState: QueuedDeliveryState,
    opts?: { statusNote?: string | null },
  ): void;
  setQueuedPromptSettings(
    conversationId: string,
    itemId: string,
    settings: QueuedTurnSettings | undefined,
    ownerUserId: string,
  ): void;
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
  takeQueuedPrompt(
    conversationId: string,
    itemId: string,
    ownerUserId: string,
  ): PersonalQueuedPrompt | undefined;
  popNextQueuedPrompt(
    conversationId: string,
    ownerUserId: string,
  ): PersonalQueuedPrompt | undefined;
  setPendingSettingsWarning(conversationId: string, warning: PendingSettingsWarning | null): void;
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

const QUEUE_STORAGE_SCOPE = "workspace-prompt-queues.v1";
const MAX_PERSISTED_CONVERSATIONS = 50;
const MAX_PERSISTED_ITEMS_PER_CONV = 20;
const MAX_PERSISTED_FILE_DATA_URL_CHARS = 512 * 1024;
const MAX_PERSISTED_TOTAL_CHARS = 2 * 1024 * 1024;

type PersistedQueuedPrompt = Omit<PersonalQueuedPrompt, "page">;
type PersistedQueueMap = Record<string, PersistedQueuedPrompt[]>;

function normalizeDeliveryStateForRestore(value: unknown): QueuedDeliveryState {
  // Transient in-flight states cannot survive a reload; restore them cleanly to queued.
  if (value === "after_turn") return "after_turn";
  return "queued";
}

function sanitizePersistedFiles(raw: unknown): EngineRunFile[] | undefined {
  if (!Array.isArray(raw) || raw.length === 0) return undefined;
  const files: EngineRunFile[] = [];
  for (const entry of raw.slice(0, 8)) {
    if (!entry || typeof entry !== "object") continue;
    const record = entry as Record<string, unknown>;
    const name = typeof record.name === "string" ? record.name.trim().slice(0, 260) : "";
    const mimeType =
      typeof record.mimeType === "string" ? record.mimeType.trim().slice(0, 120) : "";
    if (!name) continue;
    const rawDataUrl = typeof record.dataUrl === "string" ? record.dataUrl : "";
    const dataUrl =
      rawDataUrl.startsWith("data:") && rawDataUrl.length <= MAX_PERSISTED_FILE_DATA_URL_CHARS
        ? rawDataUrl
        : "";
    files.push({ name, mimeType: mimeType || "application/octet-stream", dataUrl });
  }
  return files.length ? files : undefined;
}

function normalizePersistedItem(raw: unknown): PersistedQueuedPrompt | null {
  if (!raw || typeof raw !== "object") return null;
  const record = raw as Record<string, unknown>;
  const id = typeof record.id === "string" ? record.id.trim() : "";
  const text = typeof record.text === "string" ? record.text.trim() : "";
  const ownerUserId = typeof record.ownerUserId === "string" ? record.ownerUserId.trim() : "";
  if (!id || !text || !ownerUserId) return null;
  const createdAt =
    typeof record.createdAt === "number" && Number.isFinite(record.createdAt)
      ? record.createdAt
      : Date.now();
  const files = sanitizePersistedFiles(record.files);
  const settings = sanitizePersistedSettings(record.settings);
  const statusNote =
    typeof record.statusNote === "string" && record.statusNote.trim()
      ? record.statusNote.trim().slice(0, 300)
      : undefined;
  return {
    id,
    text,
    ownerUserId,
    createdAt,
    deliveryState: normalizeDeliveryStateForRestore(record.deliveryState),
    ...(files ? { files } : {}),
    ...(settings ? { settings } : {}),
    ...(statusNote ? { statusNote } : {}),
  };
}

function normalizePersistedQueues(stored: unknown): PersistedQueueMap {
  if (!stored || typeof stored !== "object") return {};
  const result: PersistedQueueMap = {};
  const entries = Object.entries(stored as Record<string, unknown>);
  for (const [convId, list] of entries) {
    if (!convId || !Array.isArray(list)) continue;
    const normalized = list
      .slice(0, MAX_PERSISTED_ITEMS_PER_CONV)
      .map(normalizePersistedItem)
      .filter((item): item is PersistedQueuedPrompt => item !== null);
    if (normalized.length) result[convId] = normalized;
  }
  return prunePersistedQueues(result);
}

function toPersistedItem(item: PersonalQueuedPrompt): PersistedQueuedPrompt {
  // Never persist transient OpenPage reference text across reloads.
  const files = item.files?.length
    ? item.files.map((file) => ({
        name: file.name,
        mimeType: file.mimeType,
        dataUrl:
          file.dataUrl && file.dataUrl.length <= MAX_PERSISTED_FILE_DATA_URL_CHARS
            ? file.dataUrl
            : "",
      }))
    : undefined;
  return {
    id: item.id,
    text: item.text,
    ownerUserId: item.ownerUserId,
    createdAt: item.createdAt,
    deliveryState: normalizeDeliveryStateForRestore(item.deliveryState),
    ...(files ? { files } : {}),
    ...(item.settings ? { settings: item.settings } : {}),
    ...(item.statusNote ? { statusNote: item.statusNote } : {}),
  };
}

function prunePersistedQueues(map: PersistedQueueMap): PersistedQueueMap {
  const ranked = Object.entries(map)
    .filter(([, items]) => items.length > 0)
    .map(([convId, items]) => ({
      convId,
      items: items.slice(0, MAX_PERSISTED_ITEMS_PER_CONV),
      latest: Math.max(...items.map((item) => item.createdAt)),
    }))
    .sort((a, b) => b.latest - a.latest)
    .slice(0, MAX_PERSISTED_CONVERSATIONS);

  const out: PersistedQueueMap = {};
  let totalChars = 2;
  for (const entry of ranked) {
    let items = entry.items;
    let serialized = JSON.stringify(items);
    if (totalChars + serialized.length + entry.convId.length + 6 > MAX_PERSISTED_TOTAL_CHARS) {
      // Drop inline attachment payloads first so queued message text survives reloads.
      items = items.map((item) =>
        item.files?.length
          ? { ...item, files: item.files.map((f) => ({ ...f, dataUrl: "" })) }
          : item,
      );
      serialized = JSON.stringify(items);
    }
    if (totalChars + serialized.length + entry.convId.length + 6 > MAX_PERSISTED_TOTAL_CHARS) {
      continue;
    }
    out[entry.convId] = items;
    totalChars += serialized.length + entry.convId.length + 6;
  }
  return out;
}

const savedQueues = createDeviceSetting<PersistedQueueMap>({
  scope: QUEUE_STORAGE_SCOPE,
  defaults: {},
  normalize: normalizePersistedQueues,
});

/** This computer's queue keeps it, so the window doesn't. */
export const keptByHost = (item: PersonalQueuedPrompt) => item.position !== undefined;

function persistConversationQueue(conversationId: string, queue: readonly PersonalQueuedPrompt[]) {
  const persisted = queue.filter((item) => !keptByHost(item)).map(toPersistedItem);
  savedQueues.getState().set((current) => {
    const next = { ...current };
    if (persisted.length) next[conversationId] = persisted;
    else delete next[conversationId];
    return prunePersistedQueues(next);
  });
}

function hydrateInitialSessions(): Record<string, WorkspaceStructuredSessionState> {
  const persisted = savedQueues.getState().value;
  const sessions: Record<string, WorkspaceStructuredSessionState> = {};
  for (const [conversationId, queue] of Object.entries(persisted)) {
    if (!queue.length) continue;
    sessions[conversationId] = {
      ...emptySession(conversationId),
      queue: [...queue],
    };
  }
  return sessions;
}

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
    activeTurnSettings: null,
    queue: [],
    pendingSettingsWarning: null,
    error: null,
  };
}

export const useWorkspaceStructuredSessionStore = create<WorkspaceStructuredSessionStore>(
  (set, get) => ({
    sessions: hydrateInitialSessions(),

    ensureSession(conversationId) {
      const existing = get().sessions[conversationId];
      if (existing) return existing;
      const persisted = savedQueues.getState().value[conversationId];
      const created: WorkspaceStructuredSessionState = {
        ...emptySession(conversationId),
        ...(persisted?.length ? { queue: [...persisted] } : {}),
      };
      set((state) => ({
        sessions: { ...state.sessions, [conversationId]: created },
      }));
      return created;
    },

    startRun(conversationId, run, turnSettings) {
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
              activeTurnSettings:
                turnSettings !== undefined ? turnSettings : current.activeTurnSettings,
              error: null,
            },
          },
        };
      });
    },

    setActiveTurnSettings(conversationId, settings) {
      set((state) => {
        const current = state.sessions[conversationId] ?? emptySession(conversationId);
        return {
          sessions: {
            ...state.sessions,
            [conversationId]: {
              ...current,
              activeTurnSettings: settings,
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
          const last = entry.events[entry.events.length - 1];
          const canCoalesceText =
            kind === "text_delta" &&
            !opts?.clearActive &&
            typeof payload.delta === "string" &&
            last?.kind === "text_delta" &&
            typeof last.payload.delta === "string";
          const canCoalesceReasoning =
            kind === "reasoning_delta" &&
            !opts?.clearActive &&
            typeof payload.delta === "string" &&
            last?.kind === "reasoning_delta" &&
            typeof last.payload.delta === "string" &&
            last.payload.item_id === payload.item_id;
          if (canCoalesceText || canCoalesceReasoning) {
            const merged: StructuredRunEvent = {
              ...last,
              timestamp,
              payload: {
                ...last.payload,
                delta: (last.payload.delta as string) + (payload.delta as string),
              },
            };
            const events = entry.events.slice(0, -1);
            events.push(merged);
            return {
              ...entry,
              events,
              status: opts?.status ?? entry.status,
            };
          }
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
        const clearingActive = Boolean(opts?.clearActive && current.activeRunId === runId);
        const approvalDelta =
          current.activeRunId === runId
            ? kind === "approval_request"
              ? 1
              : kind === "approval_decision"
                ? -1
                : 0
            : 0;
        const nextPendingApprovals = clearingActive
          ? 0
          : Math.max(0, (current.pendingApprovals ?? 0) + approvalDelta);
        return {
          sessions: {
            ...state.sessions,
            [conversationId]: {
              ...current,
              runs,
              activeRunId: clearingActive ? null : current.activeRunId,
              activeTurnSettings: clearingActive ? null : current.activeTurnSettings,
              pendingApprovals: nextPendingApprovals,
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
        const clearingActive = isTerminal && current.activeRunId === event.run_id;
        const approvalDelta =
          current.activeRunId === event.run_id
            ? event.kind === "approval_request"
              ? 1
              : event.kind === "approval_decision"
                ? -1
                : 0
            : 0;
        const nextPendingApprovals = clearingActive
          ? 0
          : Math.max(0, (current.pendingApprovals ?? 0) + approvalDelta);
        return {
          sessions: {
            ...state.sessions,
            [conversationId]: {
              ...current,
              runs,
              activeRunId: clearingActive ? null : current.activeRunId,
              activeTurnSettings: clearingActive ? null : current.activeTurnSettings,
              pendingApprovals: nextPendingApprovals,
            },
          },
        };
      });
    },

    enqueuePrompt(conversationId, text, ownerUserId, files, page, opts) {
      const item: PersonalQueuedPrompt = {
        id: makeSessionItemId("q"),
        text: text.trim(),
        ...(files?.length ? { files } : {}),
        ...(page ? { page } : {}),
        ownerUserId,
        createdAt: Date.now(),
        deliveryState: opts?.deliveryState ?? "queued",
        ...(opts?.settings ? { settings: opts.settings } : {}),
        ...(opts?.statusNote ? { statusNote: opts.statusNote } : {}),
      };
      let nextQueue: PersonalQueuedPrompt[] = [];
      set((state) => {
        const current = state.sessions[conversationId] ?? emptySession(conversationId);
        nextQueue = [...current.queue, item];
        return {
          sessions: {
            ...state.sessions,
            [conversationId]: {
              ...current,
              queue: nextQueue,
            },
          },
        };
      });
      persistConversationQueue(conversationId, nextQueue);
      return item;
    },

    showWaiting(conversationId, waiting, { all } = {}) {
      set((state) => {
        const current = state.sessions[conversationId];
        if (!current && !waiting.length) return state;
        const session = current ?? emptySession(conversationId);
        const byId = new Map(
          session.queue.filter((item) => keptByHost(item) && !all).map((item) => [item.id, item]),
        );
        const steering = new Set(
          session.queue.filter((item) => item.deliveryState === "steering").map(({ id }) => id),
        );
        for (const item of waiting)
          byId.set(item.id, steering.has(item.id) ? { ...item, deliveryState: "steering" } : item);
        const kept = [...byId.values()].sort((a, b) => a.position! - b.position!);
        return {
          sessions: {
            ...state.sessions,
            [conversationId]: {
              ...session,
              queue: [...kept, ...session.queue.filter((item) => !keptByHost(item))],
            },
          },
        };
      });
    },

    dropRun(conversationId, runId) {
      set((state) => {
        const current = state.sessions[conversationId];
        if (!current?.runs.some(({ run }) => run.id === runId)) return state;
        const isActive = current.activeRunId === runId;
        return {
          sessions: {
            ...state.sessions,
            [conversationId]: {
              ...current,
              runs: current.runs.filter(({ run }) => run.id !== runId),
              activeRunId: isActive ? null : current.activeRunId,
              activeTurnSettings: isActive ? null : current.activeTurnSettings,
            },
          },
        };
      });
    },

    setQueuedDeliveryState(conversationId, itemId, deliveryState, opts) {
      let updatedQueue: PersonalQueuedPrompt[] | null = null;
      set((state) => {
        const current = state.sessions[conversationId];
        if (!current) return state;
        let matched = false;
        const queue = current.queue.map((item) => {
          if (item.id !== itemId) return item;
          matched = true;
          const nextNote =
            opts?.statusNote === null
              ? undefined
              : opts?.statusNote !== undefined
                ? opts.statusNote
                : item.statusNote;
          return {
            ...item,
            deliveryState,
            ...(nextNote ? { statusNote: nextNote } : { statusNote: undefined }),
          };
        });
        if (!matched) return state;
        updatedQueue = queue;
        return {
          sessions: {
            ...state.sessions,
            [conversationId]: { ...current, queue },
          },
        };
      });
      if (updatedQueue) persistConversationQueue(conversationId, updatedQueue);
    },

    setQueuedPromptSettings(conversationId, itemId, settings, ownerUserId) {
      let updatedQueue: PersonalQueuedPrompt[] | null = null;
      set((state) => {
        const current = state.sessions[conversationId];
        if (!current) return state;
        let matched = false;
        const queue = current.queue.map((item) => {
          if (item.id !== itemId || item.ownerUserId !== ownerUserId) return item;
          matched = true;
          return {
            ...item,
            ...(settings ? { settings } : { settings: undefined }),
          };
        });
        if (!matched) return state;
        updatedQueue = queue;
        return {
          sessions: {
            ...state.sessions,
            [conversationId]: { ...current, queue },
          },
        };
      });
      if (updatedQueue) persistConversationQueue(conversationId, updatedQueue);
    },

    reorderQueue(conversationId, itemId, targetIndex, ownerUserId) {
      let updatedQueue: PersonalQueuedPrompt[] | null = null;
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
        updatedQueue = next;
        return {
          sessions: {
            ...state.sessions,
            [conversationId]: { ...current, queue: next },
          },
        };
      });
      if (updatedQueue) persistConversationQueue(conversationId, updatedQueue);
    },

    editQueuedPrompt(conversationId, itemId, nextText, ownerUserId) {
      const trimmed = nextText.trim();
      if (!trimmed) return;
      let updatedQueue: PersonalQueuedPrompt[] | null = null;
      set((state) => {
        const current = state.sessions[conversationId];
        if (!current) return state;
        let matched = false;
        const queue = current.queue.map((item) => {
          if (item.id !== itemId || item.ownerUserId !== ownerUserId) return item;
          matched = true;
          return { ...item, text: trimmed };
        });
        if (!matched) return state;
        updatedQueue = queue;
        return {
          sessions: {
            ...state.sessions,
            [conversationId]: { ...current, queue },
          },
        };
      });
      if (updatedQueue) persistConversationQueue(conversationId, updatedQueue);
    },

    cancelQueuedPrompt(conversationId, itemId, ownerUserId) {
      let updatedQueue: PersonalQueuedPrompt[] | null = null;
      set((state) => {
        const current = state.sessions[conversationId];
        if (!current) return state;
        const queue = current.queue.filter(
          (item) => !(item.id === itemId && item.ownerUserId === ownerUserId),
        );
        if (queue.length === current.queue.length) return state;
        updatedQueue = queue;
        return {
          sessions: {
            ...state.sessions,
            [conversationId]: { ...current, queue },
          },
        };
      });
      if (updatedQueue) persistConversationQueue(conversationId, updatedQueue);
    },

    takeQueuedPrompt(conversationId, itemId, ownerUserId) {
      const current = get().sessions[conversationId];
      if (!current) return undefined;
      const item = current.queue.find(
        (entry) => entry.id === itemId && entry.ownerUserId === ownerUserId,
      );
      if (!item) return undefined;
      let updatedQueue: PersonalQueuedPrompt[] = [];
      set((state) => {
        const latest = state.sessions[conversationId];
        if (!latest) return state;
        updatedQueue = latest.queue.filter((q) => q.id !== item.id);
        return {
          sessions: {
            ...state.sessions,
            [conversationId]: {
              ...latest,
              queue: updatedQueue,
            },
          },
        };
      });
      persistConversationQueue(conversationId, updatedQueue);
      return item;
    },

    popNextQueuedPrompt(conversationId, ownerUserId) {
      const current = get().sessions[conversationId];
      if (!current) return undefined;
      const idx = current.queue.findIndex(
        (item) =>
          !keptByHost(item) && item.ownerUserId === ownerUserId && item.deliveryState !== "sending",
      );
      if (idx < 0) return undefined;
      const [item] = current.queue.slice(idx, idx + 1);
      if (!item) return undefined;
      let updatedQueue: PersonalQueuedPrompt[] = [];
      set((state) => {
        const latest = state.sessions[conversationId];
        if (!latest) return state;
        updatedQueue = latest.queue.filter((q) => q.id !== item.id);
        return {
          sessions: {
            ...state.sessions,
            [conversationId]: {
              ...latest,
              queue: updatedQueue,
            },
          },
        };
      });
      persistConversationQueue(conversationId, updatedQueue);
      return item;
    },

    setPendingSettingsWarning(conversationId, warning) {
      set((state) => {
        const current = state.sessions[conversationId] ?? emptySession(conversationId);
        return {
          sessions: {
            ...state.sessions,
            [conversationId]: {
              ...current,
              pendingSettingsWarning: warning,
            },
          },
        };
      });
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
      const adopted: { queue: PersonalQueuedPrompt[] | null } = { queue: null };
      set((state) => {
        const source = state.sessions[fromConversationId];
        if (!source) return state;
        const target = state.sessions[toConversationId];
        const next = { ...state.sessions };
        delete next[fromConversationId];
        if (!target) {
          adopted.queue = source.queue;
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
          adopted.queue = mergedQueue;
          next[toConversationId] = {
            ...target,
            runs: mergedRuns,
            activeRunId: target.activeRunId ?? source.activeRunId,
            activeTurnSettings: target.activeTurnSettings ?? source.activeTurnSettings,
            queue: mergedQueue,
            pendingSettingsWarning: target.pendingSettingsWarning ?? source.pendingSettingsWarning,
            error: target.error ?? source.error,
          };
        }
        return { sessions: next };
      });
      if (adopted.queue !== null) {
        const finalQueue: PersonalQueuedPrompt[] = adopted.queue;
        savedQueues.getState().set((current) => {
          const next = { ...current };
          delete next[fromConversationId];
          const own = finalQueue.filter((item) => !keptByHost(item));
          if (own.length) next[toConversationId] = own.map(toPersistedItem);
          else delete next[toConversationId];
          return prunePersistedQueues(next);
        });
      }
    },

    resetSession(conversationId) {
      const current = get().sessions[conversationId];
      if (current?.activeRunId) runStreamedLength.delete(current.activeRunId);
      set((state) => {
        const next = { ...state.sessions };
        delete next[conversationId];
        return { sessions: next };
      });
      persistConversationQueue(conversationId, []);
    },

    resetAll() {
      runStreamedLength.clear();
      set({ sessions: {} });
      savedQueues.getState().set({});
    },
  }),
);

// Merge asynchronously loaded native device-setting queues (SQLite / multi-window updates)
// into in-memory sessions without clobbering active turns or live local edits.
savedQueues.subscribe((settingState, prevSettingState) => {
  if (
    settingState.value === prevSettingState.value &&
    settingState.loaded === prevSettingState.loaded
  ) {
    return;
  }
  const persisted = settingState.value;
  useWorkspaceStructuredSessionStore.setState((state) => {
    let changed = false;
    const nextSessions = { ...state.sessions };
    for (const [conversationId, storedQueue] of Object.entries(persisted)) {
      if (!storedQueue.length) continue;
      const existing = nextSessions[conversationId];
      if (!existing) {
        nextSessions[conversationId] = {
          ...emptySession(conversationId),
          queue: [...storedQueue],
        };
        changed = true;
      } else if (existing.queue.length === 0 && !existing.activeRunId) {
        nextSessions[conversationId] = {
          ...existing,
          queue: [...storedQueue],
        };
        changed = true;
      }
    }
    return changed ? { sessions: nextSessions } : state;
  });
});

accountResets.listen(() => {
  useWorkspaceStructuredSessionStore.getState().resetAll();
});
