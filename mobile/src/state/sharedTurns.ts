import type { StructuredRunEvent } from "@misty/agent-kit/bots/structuredTranscript";
import { turnIsOver, type ConversationTurn, type TurnStatus } from "@misty/agent-kit/conversation/savedTurns";
import { mergeTurns, turnNote, turnTime, type SharedTurn } from "@misty/together/sharedWorkspaces";

export type ChatTurns = {
  turns: SharedTurn[];
  /** The newest change of these turns that is known here. */
  change: number;
  hasOlder: boolean;
};

export const newestChange = (turns: readonly SharedTurn[], from = 0) => turns.reduce((change, turn) => Math.max(change, turn.change), from);

/** Puts what changed into what is known. Older messages come a page at a time, so one that changed further back waits for its own page. */
export function withFresh(known: ChatTurns, fresh: readonly SharedTurn[]): ChatTurns {
  const [first] = known.turns;
  const reached = known.hasOlder && first ? fresh.filter((turn) => Date.parse(turn.created_at) >= Date.parse(first.created_at)) : fresh;
  return { ...known, turns: mergeTurns(known.turns, reached), change: newestChange(fresh, known.change) };
}

/** Messages that wait are in the queue instead, and one taken out before it ran was never answered. */
const inChat = (turn: SharedTurn) => turn.state !== "queued" && !(turn.state === "canceled" && !turn.started_at && !turn.turn);

/** A chat's turns in the order they ran. */
export const chatOrder = (turns: readonly SharedTurn[]) => turns.filter(inChat).sort((a, b) => turnTime(a) - turnTime(b) || a.id.localeCompare(b.id));

/** The queue in a new order. The running turn stays in front. */
export function queueInOrder(queue: readonly SharedTurn[], order: readonly string[]) {
  const place = (turn: SharedTurn) => {
    if (turn.state === "running") return -1;
    const at = order.indexOf(turn.id);
    return at < 0 ? order.length : at;
  };
  return [...queue].sort((a, b) => place(a) - place(b));
}

const built = new WeakMap<SharedTurn, { key: string; turn: ConversationTurn }>();

/** The turn as any other conversation has one, ended the way the server says it ended. `name` is who sent it. */
export function turnOfShared(shared: SharedTurn, name: string): ConversationTurn {
  const key = JSON.stringify([
    name,
    shared.question_answers?.map(
      (qa) => `${qa.request_id}:${qa.answered_by_user_id}:${qa.delivered_at ?? ""}`,
    ) ?? [],
  ]);
  const known = built.get(shared);
  if (known?.key === key) return known.turn;
  const turn = read(shared, name);
  built.set(shared, { key, turn });
  return turn;
}

function read(shared: SharedTurn, name: string): ConversationTurn {
  const { turn: saved, state } = shared;
  const at = shared.started_at || shared.finished_at || shared.created_at;
  const files = shared.attachments?.length
    ? shared.attachments.map(({ name: fileName, mime, size }) => ({ name: fileName, mime, size }))
    : saved?.run.files;
  const run = {
    ...saved?.run,
    id: saved?.run.id ?? shared.id,
    owner_user_id: shared.user_id,
    session_id: shared.chat_id,
    prompt: shared.text || saved?.run.prompt || "",
    ...(files?.length ? { files } : {}),
    created_at: at,
    // Only a person starts a turn here, whatever its upload says.
    by_itself: undefined,
  };
  const rawEvents = saved?.events ?? [];
  const answersByReq = shared.question_answers?.length
    ? new Map(shared.question_answers.map((qa) => [qa.request_id, qa]))
    : undefined;
  const events = answersByReq
    ? rawEvents.map((event) => {
        if (event.kind !== "item") return event;
        const item = event.payload.item as Record<string, unknown> | undefined;
        if (!item || item.type !== "input_request" || typeof item.requestId !== "string") return event;
        const recorded = answersByReq.get(item.requestId);
        if (!recorded) return event;
        // Do not overwrite an already-answered host snapshot with a server-recorded teammate
        // answer unless that teammate answer was actually delivered to the host.
        if (item.answers != null && !recorded.delivered_at) return event;
        return {
          ...event,
          payload: {
            ...event.payload,
            item: {
              ...item,
              ...(item.answers == null ? { answers: recorded.answer, status: "completed" } : {}),
              answeredByUserId: item.answeredByUserId || recorded.answered_by_user_id || null,
              answeredByName: item.answeredByName || recorded.answered_by_name || null,
            },
          },
        };
      })
    : rawEvents;
  const status = saved?.status ?? "running";
  const seq = Math.max(saved?.nextSeq ?? 1, ...events.map((event) => event.seq + 1));
  const as = (next: TurnStatus, kind?: string, payload: StructuredRunEvent["payload"] = {}): ConversationTurn => ({
    run,
    events: kind ? [...events, { run_id: run.id, seq, kind, timestamp: shared.finished_at || events.at(-1)?.timestamp || at, payload }] : events,
    nextSeq: kind ? seq + 1 : seq,
    status: next,
  });
  switch (state) {
    case "running":
      return events.length ? as("running") : as("running", "running");
    case "canceled":
      return status === "canceled" ? as("canceled") : as("canceled", "canceled");
    case "done":
      return turnIsOver(status) ? as(status) : as("completed", "completed");
    default:
      return as("failed", "failed", { error: turnNote(shared, name) });
  }
}

const titleLength = 60;

/** A chat is named after the first line of its first message. */
export function chatTitle(text: string) {
  const line = text.trim().split("\n")[0]!.replace(/\s+/g, " ");
  if (line.length <= titleLength) return line;
  const cut = line.slice(0, titleLength);
  return cut.slice(0, Math.max(cut.lastIndexOf(" "), titleLength / 2)).trim();
}
