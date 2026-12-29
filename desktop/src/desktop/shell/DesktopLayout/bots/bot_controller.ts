import { create } from "zustand";
import {
  withEvent,
  withSavedRuns,
  withSentRun,
  type BotThreadRun,
  type BotThreadState,
} from "@misty/work/bots/bot_runs";
import type { BotApprovalQuestion, BotJobRecord } from "@misty/work/bots/bot_job_types";
import type { ConversationTurn } from "@misty/work/conversation/saved_turns";
import { botRunId, type QueuedMessage } from "@misty/work/host/queued_messages";
import type { StructuredRunDescriptor } from "@/features/agents/transcript";

/** What this window shows of the owner's conversations with Bots, by conversation. They run side by side. */
interface BotControllerStoreState {
  threads: Record<string, BotThreadState>;
  jobs: Record<string, BotJobRecord[]>;
  questions: Record<string, BotApprovalQuestion[]>;
  /** Messages the Bot's computer hasn't read yet. */
  queues: Record<string, QueuedMessage[]>;
  /** The run that was asked to stop. */
  stopping: Record<string, string | null>;

  /** Puts in what this computer kept from before Bots' threads were on the server. */
  seedBotRuns: (chatId: string, runs: BotThreadRun[]) => void;
  /** Puts in the turns the server has, from every device. */
  showSavedTurns: (chatId: string, turns: readonly ConversationTurn[]) => void;
  /** Shows a message at once, before the Bot's computer has started on it. */
  showSentRun: (chatId: string, run: StructuredRunDescriptor) => void;
  /** Says in the chat why a message didn't get through. */
  failRun: (chatId: string, runId: string, error: string) => void;
  setQueue: (chatId: string, messages: readonly QueuedMessage[]) => void;
  setJobs: (chatId: string, jobs: BotJobRecord[]) => void;
  setQuestions: (chatId: string, questions: BotApprovalQuestion[]) => void;
  removeQuestion: (chatId: string, questionId: string) => void;
  setStopping: (chatId: string, runId: string | null) => void;
  forget: (chatIds: readonly string[]) => void;
}

const emptyThread = (chatId: string): BotThreadState => ({
  botId: chatId,
  runs: [],
  activeRunId: null,
});

export const useBotControllerStore = create<BotControllerStoreState>((set, get) => {
  const changeThread = (chatId: string, change: (thread: BotThreadState) => BotThreadState) => {
    const thread = get().threads[chatId] ?? emptyThread(chatId);
    const next = change(thread);
    if (next === thread) return;
    set((state) => ({
      threads: { ...state.threads, [chatId]: next },
      ...(state.stopping[chatId] && state.stopping[chatId] !== next.activeRunId
        ? { stopping: { ...state.stopping, [chatId]: null } }
        : {}),
    }));
  };

  return {
    threads: {},
    jobs: {},
    questions: {},
    queues: {},
    stopping: {},

    seedBotRuns: (chatId, runs) =>
      changeThread(chatId, (thread) => {
        const known = new Set(thread.runs.map((entry) => entry.run.id));
        const first = thread.runs.find((entry) => !entry.scheduled)?.run.created_at ?? "9";
        const missing = runs.filter(
          ({ run }) => !known.has(run.id) && (run.created_at ?? "") < first,
        );
        return missing.length ? { ...thread, runs: [...missing, ...thread.runs] } : thread;
      }),

    showSavedTurns: (chatId, turns) => {
      if (turns.length) changeThread(chatId, (thread) => withSavedRuns(thread, turns));
    },

    showSentRun: (chatId, run) =>
      changeThread(chatId, (thread) => withSentRun(thread, run, run.request_id ?? run.id)),

    failRun: (chatId, runId, error) =>
      changeThread(chatId, (thread) => {
        const entry = thread.runs.find((item) => item.run.id === runId);
        return entry && entry.status !== "failed"
          ? withEvent(thread, runId, "failed", { error })
          : thread;
      }),

    setQueue(chatId, messages) {
      for (const message of messages) {
        if (message.state === "refused")
          get().failRun(
            chatId,
            botRunId(message.id),
            message.refusal ?? "The message didn't get through.",
          );
      }
      set((state) => ({ queues: { ...state.queues, [chatId]: [...messages] } }));
    },

    setJobs: (chatId, jobs) => set((state) => ({ jobs: { ...state.jobs, [chatId]: jobs } })),

    setQuestions: (chatId, questions) =>
      set((state) => ({ questions: { ...state.questions, [chatId]: questions } })),

    removeQuestion: (chatId, questionId) =>
      set((state) => ({
        questions: {
          ...state.questions,
          [chatId]: (state.questions[chatId] ?? []).filter((item) => item.id !== questionId),
        },
      })),

    setStopping: (chatId, runId) =>
      set((state) => ({ stopping: { ...state.stopping, [chatId]: runId } })),

    forget(chatIds) {
      const without = <T>(kept: Record<string, T>) =>
        Object.fromEntries(Object.entries(kept).filter(([id]) => !chatIds.includes(id)));
      set((state) => ({
        threads: without(state.threads),
        jobs: without(state.jobs),
        questions: without(state.questions),
        queues: without(state.queues),
        stopping: without(state.stopping),
      }));
    },
  };
});
