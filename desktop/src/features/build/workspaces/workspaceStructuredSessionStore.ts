import { create } from "zustand";
import {
  turnIsOver,
  withSavedTurns,
  type ConversationTurn,
  type TurnStatus,
} from "@misty/agent-kit/conversation/savedTurns";
import type { OpenPage } from "@misty/agent-kit/runs/openPage";
import { accountResets } from "@features/account/accountSeams";
import type { StructuredRunDescriptor, StructuredRunEvent } from "@features/agents/transcript";
import type { QueuedTurnSettings, SettingChange } from "./queuedPromptSettings";
import {
  keptByHost,
  persistConversationQueue,
  savedQueues,
  type PersonalQueuedPrompt,
  type QueuedDeliveryState,
  type QueuedFile,
} from "./queuedPrompts";

export { keptByHost };
export type {
  PersonalQueuedPrompt,
  QueuedDeliveryState,
  QueuedFile,
  QueuedTurnSettings,
  SettingChange,
};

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
  error: string | null;
  /** Whether earlier turns are saved and not shown yet. */
  hasOlder?: boolean;
}

/** Whether the running turn waits for the person to allow something. */
export function sessionNeedsApproval(live: WorkspaceStructuredSessionState): boolean {
  const waiting = new Set<unknown>();
  const active = live.runs.find((item) => item.run.id === live.activeRunId);
  for (const { kind, payload } of active?.events ?? []) {
    if (kind === "approval_request") waiting.add(payload.approval_id);
    else if (kind === "approval_decision") waiting.delete(payload.approval_id);
  }
  return waiting.size > 0;
}

interface WorkspaceStructuredSessionStore {
  sessions: Record<string, WorkspaceStructuredSessionState>;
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

export const makeSessionItemId = (prefix: string) => `${prefix}_${crypto.randomUUID()}`;

const emptySession = (conversationId: string): WorkspaceStructuredSessionState => ({
  conversationId,
  runs: [],
  activeRunId: null,
  activeTurnSettings: null,
  queue: [],
  pendingSettingsWarning: null,
  error: null,
});

const initialSessions = () =>
  Object.fromEntries(
    Object.entries(savedQueues.getState().value)
      .filter(([, queue]) => queue.length)
      .map(([id, queue]) => [id, { ...emptySession(id), queue: [...queue] }]),
  );

const endedRun = { activeRunId: null, activeTurnSettings: null };

/** The event with more of the same text in it, when `payload` only goes on with what it says. */
function continued(
  last: StructuredRunEvent | undefined,
  kind: string,
  payload: Record<string, unknown>,
): StructuredRunEvent | undefined {
  if (
    !last ||
    last.kind !== kind ||
    (kind !== "text_delta" && kind !== "reasoning_delta") ||
    (kind === "reasoning_delta" && last.payload.item_id !== payload.item_id) ||
    typeof last.payload.delta !== "string" ||
    typeof payload.delta !== "string"
  )
    return undefined;
  return { ...last, payload: { ...last.payload, delta: last.payload.delta + payload.delta } };
}

export const useWorkspaceStructuredSessionStore = create<WorkspaceStructuredSessionStore>(
  (set, get) => {
    type Session = WorkspaceStructuredSessionState;
    /** Changes a conversation that is here. Nothing happens when `change` returns nothing. */
    const change = (id: string, patch: (session: Session) => Partial<Session> | undefined) =>
      set((state) => {
        const session = state.sessions[id];
        const next = session && patch(session);
        return next ? { sessions: { ...state.sessions, [id]: { ...session, ...next } } } : state;
      });
    /** Changes a conversation, or starts it. */
    const put = (id: string, patch: (session: Session) => Partial<Session>) =>
      set(({ sessions }) => {
        const session = sessions[id] ?? emptySession(id);
        return { sessions: { ...sessions, [id]: { ...session, ...patch(session) } } };
      });
    /** Changes what waits in a conversation, and keeps it over a reload. */
    const changeQueue = (
      id: string,
      next: (queue: PersonalQueuedPrompt[]) => PersonalQueuedPrompt[] | undefined,
    ) => {
      const session = get().sessions[id];
      const queue = session && next(session.queue);
      if (!queue) return;
      change(id, () => ({ queue }));
      persistConversationQueue(id, queue);
    };
    const changeItem = (
      id: string,
      matches: (item: PersonalQueuedPrompt) => boolean,
      patch: Partial<PersonalQueuedPrompt>,
    ) =>
      changeQueue(id, (queue) =>
        queue.some(matches)
          ? queue.map((item) => (matches(item) ? { ...item, ...patch } : item))
          : undefined,
      );
    const take = (id: string, matches: (item: PersonalQueuedPrompt) => boolean) => {
      const taken = get().sessions[id]?.queue.find(matches);
      if (taken) changeQueue(id, (queue) => queue.filter((item) => item.id !== taken.id));
      return taken;
    };
    const ownItem = (itemId: string, ownerUserId: string) => (item: PersonalQueuedPrompt) =>
      item.id === itemId && item.ownerUserId === ownerUserId;

    return {
      sessions: initialSessions(),

      startRun(conversationId, run, turnSettings) {
        const createdAt = run.created_at ?? new Date().toISOString();
        const entry: WorkspaceStructuredRun = {
          run: { ...run, created_at: createdAt },
          events: [{ run_id: run.id, seq: 1, kind: "accepted", timestamp: createdAt, payload: {} }],
          nextSeq: 2,
          status: "running",
        };
        put(conversationId, (session) => ({
          runs: [...session.runs, entry],
          activeRunId: run.id,
          activeTurnSettings:
            turnSettings !== undefined ? turnSettings : session.activeTurnSettings,
          error: null,
        }));
      },

      setActiveTurnSettings: (conversationId, settings) =>
        put(conversationId, () => ({ activeTurnSettings: settings })),

      rekeyRun(conversationId, fromRunId, toRunId) {
        if (!fromRunId || !toRunId || fromRunId === toRunId) return;
        change(conversationId, ({ runs, activeRunId }) => ({
          runs: runs.map((entry) =>
            entry.run.id === fromRunId
              ? {
                  ...entry,
                  run: { ...entry.run, id: toRunId },
                  events: entry.events.map((event) => ({ ...event, run_id: toRunId })),
                }
              : entry,
          ),
          activeRunId: activeRunId === fromRunId ? toRunId : activeRunId,
        }));
      },

      appendEvent(conversationId, runId, kind, payload, opts = {}) {
        const timestamp = (opts.at ? new Date(opts.at) : new Date()).toISOString();
        change(conversationId, (session) => {
          const entry = session.runs.find(({ run }) => run.id === runId);
          if (!entry) return undefined;
          const more = continued(entry.events.at(-1), kind, payload);
          const event = { run_id: runId, seq: entry.nextSeq, kind, timestamp, payload };
          const next: WorkspaceStructuredRun = {
            ...entry,
            status: opts.status ?? entry.status,
            ...(more
              ? { events: [...entry.events.slice(0, -1), { ...more, timestamp }] }
              : { events: [...entry.events, event], nextSeq: entry.nextSeq + 1 }),
          };
          return {
            runs: session.runs.map((item) => (item === entry ? next : item)),
            error: opts.error !== undefined ? opts.error : session.error,
            ...(opts.clearActive && session.activeRunId === runId ? endedRun : {}),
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
        put(conversationId, () => ({}));
        changeQueue(conversationId, (queue) => [...queue, item]);
        return item;
      },

      showWaiting(conversationId, waiting, { all } = {}) {
        if (!waiting.length && !get().sessions[conversationId]) return;
        put(conversationId, ({ queue }) => {
          const byId = new Map(
            queue.filter((item) => keptByHost(item) && !all).map((item) => [item.id, item]),
          );
          const steering = new Set(
            queue.filter((item) => item.deliveryState === "steering").map(({ id }) => id),
          );
          for (const item of waiting)
            byId.set(
              item.id,
              steering.has(item.id) ? { ...item, deliveryState: "steering" } : item,
            );
          const kept = [...byId.values()].sort((a, b) => a.position! - b.position!);
          return { queue: [...kept, ...queue.filter((item) => !keptByHost(item))] };
        });
      },

      dropRun(conversationId, runId) {
        change(conversationId, ({ runs, activeRunId }) =>
          runs.some(({ run }) => run.id === runId)
            ? {
                runs: runs.filter(({ run }) => run.id !== runId),
                ...(activeRunId === runId ? endedRun : {}),
              }
            : undefined,
        );
      },

      setQueuedDeliveryState(conversationId, itemId, deliveryState, opts) {
        const note = opts?.statusNote;
        changeItem(conversationId, (item) => item.id === itemId, {
          deliveryState,
          ...(note === undefined ? {} : { statusNote: note || undefined }),
        });
      },

      setQueuedPromptSettings: (conversationId, itemId, settings, ownerUserId) =>
        changeItem(conversationId, ownItem(itemId, ownerUserId), { settings }),

      reorderQueue(conversationId, itemId, targetIndex, ownerUserId) {
        changeQueue(conversationId, (queue) => {
          const from = queue.findIndex(ownItem(itemId, ownerUserId));
          const to = Math.max(0, Math.min(queue.length - 1, targetIndex));
          if (from < 0 || from === to) return undefined;
          const next = [...queue];
          next.splice(to, 0, ...next.splice(from, 1));
          return next;
        });
      },

      editQueuedPrompt(conversationId, itemId, nextText, ownerUserId) {
        const text = nextText.trim();
        if (text) changeItem(conversationId, ownItem(itemId, ownerUserId), { text });
      },

      cancelQueuedPrompt(conversationId, itemId, ownerUserId) {
        take(conversationId, ownItem(itemId, ownerUserId));
      },

      takeQueuedPrompt: (conversationId, itemId, ownerUserId) =>
        take(conversationId, ownItem(itemId, ownerUserId)),

      popNextQueuedPrompt: (conversationId, ownerUserId) =>
        take(
          conversationId,
          (item) =>
            !keptByHost(item) &&
            item.ownerUserId === ownerUserId &&
            item.deliveryState !== "sending",
        ),

      setPendingSettingsWarning: (conversationId, pendingSettingsWarning) =>
        put(conversationId, () => ({ pendingSettingsWarning })),

      showSaved(conversationId, turns, { hasOlder, newer, live } = {}) {
        put(conversationId, (session) => {
          const runs = newer
            ? withSavedTurns(session.runs, turns)
            : withSavedTurns(turns, session.runs);
          const active = live ? runs.at(-1)?.run.id : session.activeRunId;
          const activeTurn = runs.find((turn) => turn.run.id === active);
          return {
            runs,
            activeRunId: activeTurn && !turnIsOver(activeTurn.status) ? activeTurn.run.id : null,
            hasOlder: hasOlder ?? session.hasOlder,
          };
        });
      },

      adoptConversation(fromConversationId, toConversationId) {
        const { [fromConversationId]: source, ...sessions } = get().sessions;
        if (!source || !toConversationId || fromConversationId === toConversationId) return;
        const target = sessions[toConversationId] ?? emptySession(toConversationId);
        const inTarget = new Set(target.queue.map(({ id }) => id));
        const queue = [...source.queue.filter(({ id }) => !inTarget.has(id)), ...target.queue];
        set({
          sessions: {
            ...sessions,
            [toConversationId]: {
              ...source,
              ...target,
              runs: withSavedTurns(source.runs, target.runs),
              activeRunId: target.activeRunId ?? source.activeRunId,
              activeTurnSettings: target.activeTurnSettings ?? source.activeTurnSettings,
              queue,
              pendingSettingsWarning:
                target.pendingSettingsWarning ?? source.pendingSettingsWarning,
              error: target.error ?? source.error,
            },
          },
        });
        persistConversationQueue(fromConversationId, []);
        persistConversationQueue(toConversationId, queue);
      },

      resetSession(conversationId) {
        const { [conversationId]: session, ...sessions } = get().sessions;
        if (session?.activeRunId) runStreamedLength.delete(session.activeRunId);
        set({ sessions });
        persistConversationQueue(conversationId, []);
      },

      resetAll() {
        runStreamedLength.clear();
        set({ sessions: {} });
        savedQueues.getState().set({});
      },
    };
  },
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
