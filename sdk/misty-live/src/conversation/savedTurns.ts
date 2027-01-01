import type { StructuredRunDescriptor, StructuredRunEvent } from "@misty/agent-kit/bots/structuredTranscript";
import { itemEvent, usageEvent } from "@misty/agent-kit/turns/recordedItems";

export type TurnStatus = "running" | "needs_you" | "completed" | "failed" | "canceled";

/** One request and everything the agent did for it, as a computer saves it and the server keeps it. */
export interface ConversationTurn {
  run: StructuredRunDescriptor;
  events: StructuredRunEvent[];
  nextSeq: number;
  status: TurnStatus;
}

const statuses = new Set<string>(["running", "needs_you", "completed", "failed", "canceled"]);

export const turnIsOver = (status: TurnStatus) => status !== "running" && status !== "needs_you";

export const turnStartedAt = (turn: ConversationTurn) => Date.parse(turn.run.created_at ?? "") || 0;

const streamed = new Set(["text_delta", "reasoning_delta"]);

const textOf = (event: StructuredRunEvent) =>
  String(event.payload.delta ?? event.payload.text ?? "");

/** The step an event reports, when a later report replaces it. */
const stepOf = ({ kind, payload }: StructuredRunEvent) =>
  kind === "tool_call"
    ? payload.item_id
    : kind === itemEvent
      ? (payload.item as { id?: unknown } | null | undefined)?.id
      : kind === usageEvent
        ? usageEvent
        : undefined;

/** Joins streamed text and keeps only the last report of each step, so a long turn stays small. */
export function compactEvents(events: readonly StructuredRunEvent[]): StructuredRunEvent[] {
  const kept: StructuredRunEvent[] = [];
  const steps = new Map<unknown, number>();
  for (const event of events) {
    const last = kept.at(-1);
    if (
      last &&
      streamed.has(event.kind) &&
      last.kind === event.kind &&
      last.payload.item_id === event.payload.item_id
    ) {
      kept[kept.length - 1] = {
        ...last,
        payload: { ...last.payload, text: undefined, delta: textOf(last) + textOf(event) },
      };
      continue;
    }
    const step = stepOf(event);
    const known = step === undefined ? undefined : steps.get(step);
    if (known !== undefined) {
      const first = kept[known]!;
      kept[known] = { ...event, seq: first.seq, timestamp: first.timestamp };
      continue;
    }
    if (step !== undefined) steps.set(step, kept.length);
    kept.push(event);
  }
  return kept;
}

export const compactTurn = (turn: ConversationTurn): ConversationTurn => ({
  ...turn,
  events: compactEvents(turn.events),
});

/** Reads a saved turn, or null when it is not one. */
export function readSavedTurn(value: unknown): ConversationTurn | null {
  if (!value || typeof value !== "object") return null;
  const turn = value as Partial<ConversationTurn>;
  if (
    typeof turn.run?.id !== "string" ||
    typeof turn.run.prompt !== "string" ||
    !Array.isArray(turn.events) ||
    !statuses.has(turn.status ?? "")
  )
    return null;
  const events = turn.events.filter(
    (event) =>
      typeof event?.seq === "number" &&
      typeof event.kind === "string" &&
      event.payload !== null &&
      typeof event.payload === "object",
  );
  return {
    run: turn.run,
    events,
    nextSeq: Math.max(0, ...events.map((event) => event.seq)) + 1,
    status: turn.status!,
  };
}

/** Adds turns read from storage. Newer copies replace older ones, and the turns stay in time order. */
export function withSavedTurns<T extends ConversationTurn>(
  known: readonly T[],
  saved: readonly T[],
): T[] {
  const byId = new Map(known.map((turn) => [turn.run.id, turn]));
  for (const turn of saved) byId.set(turn.run.id, turn);
  return [...byId.values()].sort((a, b) => turnStartedAt(a) - turnStartedAt(b));
}

/** What a turn's last event says when its computer stopped before the agent finished. */
export const interruptedReason = "interrupted";

/** Ends a turn whose computer stopped before the agent finished. */
export function interruptedTurn(turn: ConversationTurn, at: string): ConversationTurn {
  if (turnIsOver(turn.status)) return turn;
  return {
    ...turn,
    status: "canceled",
    nextSeq: turn.nextSeq + 1,
    events: [
      ...turn.events,
      {
        run_id: turn.run.id,
        seq: turn.nextSeq,
        kind: "canceled",
        timestamp: at,
        payload: { reason: interruptedReason },
      },
    ],
  };
}
