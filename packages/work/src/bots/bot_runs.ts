import type { HostStreamEvent, HostScheduledRun } from "../host/host_types";
import { turnIsOver, type ConversationTurn, type TurnStatus } from "../conversation/saved_turns";
import type { StructuredRunDescriptor, StructuredRunEvent } from "./structured_transcript";
import type { EngineOutput, Item } from "../turns/turn_item_types";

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
  /** Started by a schedule on the Bot's computer rather than sent from here. */
  scheduled?: boolean;
}

export interface BotThreadState {
  botId: string;
  runs: BotThreadRun[];
  activeRunId: string | null;
}

export interface BotRunEvent {
  kind:
    | "running"
    | "text_delta"
    | "message"
    | "reasoning_delta"
    | "tool_call"
    | "item"
    | "approval_request"
    | "approval_decision"
    | "completed"
    | "failed"
    | "canceled";
  payload: Record<string, unknown>;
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

export function withRun(
  thread: BotThreadState,
  run: StructuredRunDescriptor,
  requestId: string,
): BotThreadState {
  return {
    ...thread,
    runs: [...thread.runs, newRun(run, requestId)],
    activeRunId: run.id,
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
      scheduled: known?.scheduled,
    });
  }
  const sorted = [...runs.values()].sort((a, b) => startOf(a) - startOf(b));
  return {
    ...thread,
    runs: sorted,
    activeRunId: sorted.findLast((entry) => !isOver(entry.status))?.run.id ?? null,
  };
}

/** Adds what the Bot's computer ran on a schedule, once each and in time order. */
export function withScheduledRuns(
  thread: BotThreadState,
  runs: readonly HostScheduledRun[],
  bot: { sessionId: string; account: string },
): BotThreadState {
  let next = thread;
  for (const run of [...runs].sort((a, b) => a.started_at_ms - b.started_at_ms)) {
    const known = next.runs.find(
      (entry) => entry.requestId === run.occurrence_id || entry.run.id === run.run_id,
    );
    if (!known) {
      const entry = newRun(
        {
          id: run.run_id,
          owner_user_id: bot.account,
          session_id: bot.sessionId,
          prompt: run.prompt,
          created_at: new Date(run.started_at_ms).toISOString(),
        },
        run.occurrence_id,
      );
      next = {
        ...next,
        runs: [...next.runs, { ...entry, scheduled: true }].sort(
          (a, b) => Date.parse(a.run.created_at ?? "") - Date.parse(b.run.created_at ?? ""),
        ),
        activeRunId: next.activeRunId ?? (run.outcome === "running" ? run.run_id : null),
      };
    }
    if (run.outcome === "running" || (known && (known.saved || isOver(known.status)))) continue;
    const payload =
      run.outcome === "completed"
        ? { text: run.reply }
        : run.outcome === "failed"
          ? { error: run.error ?? "The scheduled run failed." }
          : {};
    next = withEvent(
      next,
      run.run_id,
      run.outcome,
      payload,
      new Date(run.finished_at_ms ?? run.started_at_ms).toISOString(),
    );
  }
  return next;
}

function asRecord(value: unknown): Record<string, unknown> {
  return value && typeof value === "object" && !Array.isArray(value)
    ? (value as Record<string, unknown>)
    : {};
}

function asString(value: unknown): string | undefined {
  return typeof value === "string" && value ? value : undefined;
}

/** Reads one event from a Bot's computer as a step of the run, or null when it is about something else. */
export function botRunEvent(
  event: HostStreamEvent,
  sessionId: string,
  runId: string | undefined,
  ownerUserId: string,
): BotRunEvent | null {
  switch (event.event) {
    case "run.interrupted":
      return runId && event.run_id === runId
        ? { kind: "canceled", payload: { reason: "interrupted" } }
        : null;
    case "engine.gate": {
      if (event.session !== sessionId) return null;
      const gate = asRecord(event.gate);
      const tool = asString(gate.tool) ?? asString(gate.kind) ?? "permission";
      return {
        kind: "approval_request",
        payload: {
          approval_id:
            asString(event.request_id) ??
            asString(gate.request_id) ??
            asString(gate.approval_id) ??
            asString(gate.id) ??
            `ask_${event.ask}`,
          tool,
          summary:
            asString(gate.summary) ??
            asString(gate.prompt) ??
            asString(gate.description) ??
            asString(gate.message) ??
            `Approve ${tool}`,
          owner_user_id: ownerUserId,
        },
      };
    }
    case "engine.granted": {
      if (event.session !== sessionId) return null;
      const grant = asRecord(event.grant);
      const approvalId =
        asString(event.request_id) ??
        asString(grant.request_id) ??
        asString(grant.approval_id) ??
        asString(grant.id);
      if (!approvalId) return null;
      return {
        kind: "approval_decision",
        payload: {
          approval_id: approvalId,
          decision: asString(grant.decision) ?? "allow_once",
          actor_user_id: asString(grant.actor_user_id) ?? ownerUserId,
        },
      };
    }
    case "engine.closed":
      return event.session === sessionId
        ? { kind: "failed", payload: { error: "The agent closed before it finished." } }
        : null;
    case "engine.output":
      return event.session === sessionId
        ? outputEvent(event.output as EngineOutput, runId, ownerUserId)
        : null;
    default:
      return null;
  }
}

function outputEvent(
  output: EngineOutput,
  runId: string | undefined,
  ownerUserId: string,
): BotRunEvent | null {
  switch (output?.type) {
    case "item_upserted":
      return runId && output.data.turnId !== runId ? null : itemEvent(output.data, ownerUserId);
    case "item_delta": {
      const { field, chunk, itemId } = output.data;
      if (field === "text")
        return { kind: "text_delta", payload: { item_id: itemId, delta: chunk } };
      if (field === "reasoning") return { kind: "reasoning_delta", payload: { delta: chunk } };
      return null;
    }
    case "terminal": {
      const end = output.data;
      if (runId && end.turnId !== runId) return null;
      if (end.outcome === "completed") return { kind: "completed", payload: {} };
      if (end.outcome === "failed") {
        return { kind: "failed", payload: { error: end.failure.message } };
      }
      return { kind: "canceled", payload: {} };
    }
    default:
      return null;
  }
}

function itemEvent(item: Item, ownerUserId: string): BotRunEvent | null {
  // What an agent the Bot started does shows under that agent.
  if (item.parentId) return { kind: "item", payload: { item } };
  switch (item.type) {
    case "assistant_message":
      return item.text ? { kind: "message", payload: { item_id: item.id, text: item.text } } : null;
    case "tool": {
      if (item.status !== "completed" && item.status !== "failed") return null;
      const failed = item.status === "failed";
      return {
        kind: "tool_call",
        payload: {
          item_id: item.id,
          tool: item.name,
          arguments: item.input ?? null,
          result: failed ? undefined : item.output,
          error: failed ? (asString(asRecord(item.output).content) ?? "Tool failed") : undefined,
        },
      };
    }
    // An agent the Bot started. Each report replaces the one before it.
    case "subagent":
      return { kind: "item", payload: { item } };
    case "approval_request":
      return item.answer
        ? {
            kind: "approval_decision",
            payload: {
              approval_id: item.requestId,
              decision: item.answer.decision,
              actor_user_id: item.answer.byUser || ownerUserId,
            },
          }
        : {
            kind: "approval_request",
            payload: {
              approval_id: item.requestId,
              tool: item.kind,
              summary: item.prompt || "Approval required",
              owner_user_id: ownerUserId,
            },
          };
    default:
      return null;
  }
}
