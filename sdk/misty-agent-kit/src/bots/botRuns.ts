import { turnIsOver, type ConversationTurn, type TurnStatus } from "@misty/live/conversation/savedTurns";
import type { StructuredRunDescriptor, StructuredRunEvent } from "./structuredTranscript";

export type BotRunStatus =
  "accepted" | "streaming" | "needs_input" | "completed" | "failed" | "canceled";

export interface BotThreadRun {
  run: StructuredRunDescriptor;
  requestId: string;
  events: StructuredRunEvent[];
  nextSeq: number;
  status: BotRunStatus;
  /** The server's copy, which the Bot's computer keeps up to date. */
  saved?: boolean;
}

export interface BotThreadState {
  botId: string;
  runs: BotThreadRun[];
  activeRunId: string | null;
}

function isOver(status: BotRunStatus): boolean {
  return status === "completed" || status === "failed" || status === "canceled";
}

function statusAfter(kind: string): BotRunStatus {
  switch (kind) {
    case "approval_request":
      return "needs_input";
    case "completed":
    case "failed":
    case "canceled":
      return kind;
    default:
      return "streaming";
  }
}

function newRun(run: StructuredRunDescriptor, requestId: string): BotThreadRun {
  const createdAt = run.created_at ?? new Date().toISOString();
  return {
    run: { ...run, request_id: requestId, created_at: createdAt },
    requestId,
    events: [
      {
        run_id: run.id,
        seq: 1,
        kind: "accepted",
        timestamp: createdAt,
        payload: { request_id: requestId },
      },
    ],
    nextSeq: 2,
    status: "accepted",
  };
}

/** Shows a message that was just sent, until the server has its turn. */
export function withSentRun(
  thread: BotThreadState,
  run: StructuredRunDescriptor,
  requestId: string,
): BotThreadState {
  if (thread.runs.some((entry) => entry.run.id === run.id)) return thread;
  return {
    ...thread,
    runs: [...thread.runs, { ...newRun(run, requestId), saved: true }],
    activeRunId: run.id,
  };
}

export function withEvent(
  thread: BotThreadState,
  runId: string,
  kind: string,
  payload: Record<string, unknown>,
  timestamp = new Date().toISOString(),
): BotThreadState {
  if (!thread.runs.some((entry) => entry.run.id === runId)) return thread;
  const status = statusAfter(kind);
  return {
    ...thread,
    activeRunId: isOver(status) && thread.activeRunId === runId ? null : thread.activeRunId,
    runs: thread.runs.map((entry) =>
      entry.run.id === runId
        ? {
            ...entry,
            events: [
              ...entry.events,
              { run_id: runId, seq: entry.nextSeq, kind, timestamp, payload },
            ],
            nextSeq: entry.nextSeq + 1,
            status,
          }
        : entry,
    ),
  };
}

const runStatus: Record<TurnStatus, BotRunStatus> = {
  running: "streaming",
  needs_you: "needs_input",
  completed: "completed",
  failed: "failed",
  canceled: "canceled",
};

const startOf = (entry: BotThreadRun) => Date.parse(entry.run.created_at ?? "") || 0;

/** Adds the turns the server has. What this device follows live stays until the server's copy of it is over. */
export function withSavedRuns(
  thread: BotThreadState,
  turns: readonly ConversationTurn[],
): BotThreadState {
  const runs = new Map(thread.runs.map((entry) => [entry.run.id, entry]));
  for (const turn of turns) {
    const known = runs.get(turn.run.id);
    if (known && !known.saved && !turnIsOver(turn.status)) continue;
    runs.set(turn.run.id, {
      run: turn.run,
      requestId: known?.requestId ?? turn.run.request_id ?? turn.run.id,
      events: turn.events,
      nextSeq: turn.nextSeq,
      status: runStatus[turn.status],
      saved: true,
    });
  }
  const sorted = [...runs.values()].sort((a, b) => startOf(a) - startOf(b));
  return {
    ...thread,
    runs: sorted,
    activeRunId: sorted.findLast((entry) => !isOver(entry.status))?.run.id ?? null,
  };
}
