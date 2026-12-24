import { create } from "zustand";
import {
  withEvent,
  withRun,
  withSavedRuns,
  type BotThreadRun,
  type BotThreadState,
} from "@misty/work/bots/bot_runs";
import type { BotApprovalQuestion, BotJobRecord } from "@misty/work/bots/bot_job_types";
import type { ConversationTurn } from "@misty/work/conversation/saved_turns";
import type { QueuedMessage } from "@misty/work/host/queued_messages";
import type { StructuredRunDescriptor } from "@/features/agents/transcript";
import { useBotsStore } from "@/features/sessions";
import {
  readPersistedSnapshot,
  writePersistedSnapshot,
  type PersistedBotControllerSnapshot,
} from "./bot_snapshot";

export interface BotBusyQueueItem {
  id: string;
  text: string;
  mode: "next_pause" | "new_job";
  deviceId: string | null;
  createdAt: number;
}

export interface BotStopStatus {
  runId: string;
  deviceId: string;
  deviceLabel: string;
  startedAt: number;
  escalated: boolean;
  hostResponded: boolean;
}

export interface BotReconnectingStatus {
  deviceId: string;
  deviceLabel: string;
}

interface BotControllerStoreState extends PersistedBotControllerSnapshot {
  jobsByBotId: Record<string, BotJobRecord[]>;
  questionsByBotId: Record<string, BotApprovalQuestion[]>;
  busyQueueByBotId: Record<string, BotBusyQueueItem[]>;
  stoppingByBotId: Record<string, BotStopStatus | null>;
  reconnectingByBotId: Record<string, BotReconnectingStatus | null>;
  waitingQueueByBotId: Record<string, QueuedMessage[]>;

  hydrateFromStorage: () => void;
  resetAll: () => void;

  /** Puts in what this computer kept from before Bots' threads were on the server. */
  seedBotRuns: (botId: string, runs: BotThreadRun[]) => void;
  /** Puts in the turns the server has, from every device. */
  showSavedTurns: (botId: string, turns: readonly ConversationTurn[]) => void;
  startBotRun: (botId: string, run: StructuredRunDescriptor, requestId: string) => void;
  rekeyBotRun: (botId: string, fromRunId: string, toRunId: string) => void;
  appendBotEvent: (
    botId: string,
    runId: string,
    kind: string,
    payload: Record<string, unknown>,
  ) => void;

  setJobs: (botId: string, jobs: BotJobRecord[]) => void;
  upsertJob: (botId: string, job: BotJobRecord) => void;
  setQuestions: (botId: string, questions: BotApprovalQuestion[]) => void;
  removeQuestion: (botId: string, questionId: string) => void;

  enqueueBusyMessage: (botId: string, item: BotBusyQueueItem) => void;
  removeBusyMessage: (botId: string, itemId: string) => void;
  popNextBusyMessage: (botId: string, mode?: "next_pause" | "new_job") => BotBusyQueueItem | null;

  setStopping: (botId: string, status: BotStopStatus | null) => void;
  setReconnecting: (botId: string, status: BotReconnectingStatus | null) => void;
  setWaitingQueue: (botId: string, messages: QueuedMessage[]) => void;

  /** Deletes a Bot for all of the owner's devices. */
  deleteBot: (botId: string) => Promise<void>;
}

const TERMINAL_EVENT_KINDS = new Set(["completed", "failed", "canceled"]);

export const useBotControllerStore = create<BotControllerStoreState>((set, get) => {
  const keep = (change: Partial<PersistedBotControllerSnapshot>) => {
    set(change);
    writePersistedSnapshot({ threadsByBotId: get().threadsByBotId });
  };

  const changeThread = (botId: string, change: (thread: BotThreadState) => BotThreadState) => {
    const { threadsByBotId } = get();
    const thread = threadsByBotId[botId] ?? { botId, runs: [], activeRunId: null };
    const next = change(thread);
    if (next !== thread) keep({ threadsByBotId: { ...threadsByBotId, [botId]: next } });
  };

  return {
    ...readPersistedSnapshot(),
    jobsByBotId: {},
    questionsByBotId: {},
    busyQueueByBotId: {},
    stoppingByBotId: {},
    reconnectingByBotId: {},
    waitingQueueByBotId: {},

    hydrateFromStorage: () => set(readPersistedSnapshot()),

    resetAll() {
      keep({ threadsByBotId: {} });
      set({
        jobsByBotId: {},
        questionsByBotId: {},
        busyQueueByBotId: {},
        stoppingByBotId: {},
        reconnectingByBotId: {},
        waitingQueueByBotId: {},
      });
    },

    seedBotRuns: (botId, runs) =>
      changeThread(botId, (thread) => {
        const known = new Set(thread.runs.map((entry) => entry.run.id));
        const first = thread.runs.find((entry) => !entry.scheduled)?.run.created_at ?? "9";
        const missing = runs.filter(
          ({ run }) => !known.has(run.id) && (run.created_at ?? "") < first,
        );
        return missing.length ? { ...thread, runs: [...missing, ...thread.runs] } : thread;
      }),

    showSavedTurns: (botId, turns) => {
      if (turns.length) changeThread(botId, (thread) => withSavedRuns(thread, turns));
    },

    startBotRun: (botId, run, requestId) =>
      changeThread(botId, (thread) =>
        thread.runs.some((entry) => entry.requestId === requestId)
          ? thread
          : withRun(thread, run, requestId),
      ),

    rekeyBotRun(botId, fromRunId, toRunId) {
      if (!fromRunId || !toRunId || fromRunId === toRunId) return;
      changeThread(botId, (thread) => ({
        ...thread,
        activeRunId: thread.activeRunId === fromRunId ? toRunId : thread.activeRunId,
        runs: thread.runs
          .filter((entry) => entry.run.id !== toRunId)
          .map((entry) =>
            entry.run.id === fromRunId
              ? {
                  ...entry,
                  run: { ...entry.run, id: toRunId },
                  events: entry.events.map((event) => ({ ...event, run_id: toRunId })),
                }
              : entry,
          ),
      }));
      const currentStop = get().stoppingByBotId[botId];
      if (currentStop && currentStop.runId === fromRunId) {
        set((state) => ({
          stoppingByBotId: {
            ...state.stoppingByBotId,
            [botId]: { ...currentStop, runId: toRunId },
          },
        }));
      }
    },

    appendBotEvent(botId, runId, kind, payload) {
      changeThread(botId, (thread) => withEvent(thread, runId, kind, payload));
      if (TERMINAL_EVENT_KINDS.has(kind)) {
        const currentStop = get().stoppingByBotId[botId];
        if (currentStop && currentStop.runId === runId) {
          set((state) => ({
            stoppingByBotId: { ...state.stoppingByBotId, [botId]: null },
          }));
        }
      }
    },

    setJobs: (botId, jobs) =>
      set((state) => ({ jobsByBotId: { ...state.jobsByBotId, [botId]: jobs } })),

    upsertJob: (botId, job) =>
      set((state) => {
        const current = state.jobsByBotId[botId] ?? [];
        const exists = current.some((item) => item.id === job.id);
        const next = exists
          ? current.map((item) => (item.id === job.id ? job : item))
          : [job, ...current];
        return { jobsByBotId: { ...state.jobsByBotId, [botId]: next } };
      }),

    setQuestions: (botId, questions) =>
      set((state) => ({ questionsByBotId: { ...state.questionsByBotId, [botId]: questions } })),

    removeQuestion: (botId, questionId) =>
      set((state) => ({
        questionsByBotId: {
          ...state.questionsByBotId,
          [botId]: (state.questionsByBotId[botId] ?? []).filter((q) => q.id !== questionId),
        },
      })),

    enqueueBusyMessage: (botId, item) =>
      set((state) => ({
        busyQueueByBotId: {
          ...state.busyQueueByBotId,
          [botId]: [...(state.busyQueueByBotId[botId] ?? []), item],
        },
      })),

    removeBusyMessage: (botId, itemId) =>
      set((state) => ({
        busyQueueByBotId: {
          ...state.busyQueueByBotId,
          [botId]: (state.busyQueueByBotId[botId] ?? []).filter((item) => item.id !== itemId),
        },
      })),

    popNextBusyMessage(botId, mode) {
      const list = get().busyQueueByBotId[botId] ?? [];
      const index = mode ? list.findIndex((item) => item.mode === mode) : 0;
      if (index < 0 || !list[index]) return null;
      const item = list[index]!;
      set((state) => ({
        busyQueueByBotId: {
          ...state.busyQueueByBotId,
          [botId]: (state.busyQueueByBotId[botId] ?? []).filter((entry) => entry.id !== item.id),
        },
      }));
      return item;
    },

    setStopping: (botId, status) =>
      set((state) => ({ stoppingByBotId: { ...state.stoppingByBotId, [botId]: status } })),

    setReconnecting: (botId, status) =>
      set((state) => ({ reconnectingByBotId: { ...state.reconnectingByBotId, [botId]: status } })),

    setWaitingQueue: (botId, messages) =>
      set((state) => ({
        waitingQueueByBotId: { ...state.waitingQueueByBotId, [botId]: messages },
      })),

    async deleteBot(botId) {
      await useBotsStore.getState().deleteBot(botId);
      set((state) => {
        const nextThreads = { ...state.threadsByBotId };
        const nextJobs = { ...state.jobsByBotId };
        const nextQuestions = { ...state.questionsByBotId };
        const nextBusy = { ...state.busyQueueByBotId };
        const nextStop = { ...state.stoppingByBotId };
        const nextReconnect = { ...state.reconnectingByBotId };
        const nextWaiting = { ...state.waitingQueueByBotId };
        delete nextThreads[botId];
        delete nextJobs[botId];
        delete nextQuestions[botId];
        delete nextBusy[botId];
        delete nextStop[botId];
        delete nextReconnect[botId];
        delete nextWaiting[botId];
        writePersistedSnapshot({ threadsByBotId: nextThreads });
        return {
          threadsByBotId: nextThreads,
          jobsByBotId: nextJobs,
          questionsByBotId: nextQuestions,
          busyQueueByBotId: nextBusy,
          stoppingByBotId: nextStop,
          reconnectingByBotId: nextReconnect,
          waitingQueueByBotId: nextWaiting,
        };
      });
    },
  };
});
