import { engineDisplayName } from "@/features/agents/engine_catalog";
import {
  buildStructuredTranscript,
  type StructuredRunDescriptor,
  type StructuredRunEvent,
} from "@misty/work/bots/structured_transcript";
import type { GlobalAiConversation } from "@misty/work/conversation/conversation_types";
import { turnIsOver } from "@misty/work/conversation/saved_turns";
import type { Item } from "@misty/work/turns/turn_item_types";
import { terminalStatus } from "@misty/work/turns/turn_items";
import { questionWaiting } from "@misty/work/turns/turn_view";
import {
  turnNote,
  turnTime,
  type SharedChat,
  type SharedTurn,
} from "@misty/work/spaces/shared_workspaces";

export interface SharedTurnView {
  turn: SharedTurn;
  /** What the steps of this turn are kept under. */
  runId: string;
  items: Item[];
  live: boolean;
  /** Something the agent asked and still waits for. */
  waiting: boolean;
  messages: GlobalAiConversation["messages"];
}

export interface Viewer {
  id: string;
  nameOf(userId: string): string;
  avatarOf?(userId: string): number;
}

const startedAt = (turn: SharedTurn) => turn.started_at || turn.finished_at || turn.created_at;

/** Messages that wait are in the queue instead, and one taken out before it ran was never answered. */
const inChat = (turn: SharedTurn) =>
  turn.state !== "queued" && !(turn.state === "canceled" && !turn.started_at && !turn.turn);

/** The turn's own record, ended the way the server says it ended. */
function recordOf(turn: SharedTurn, note: string) {
  const at = startedAt(turn);
  const saved = turn.turn;
  const run: StructuredRunDescriptor = {
    ...saved?.run,
    id: saved?.run.id ?? turn.id,
    owner_user_id: turn.user_id,
    session_id: turn.chat_id,
    prompt: turn.text || saved?.run.prompt || "",
    created_at: at,
    // Everyone in the workspace writes here, so nobody's words may pass for a turn that nobody typed.
    by_itself: undefined,
  };
  const events = saved?.events ?? [];
  const status = saved?.status ?? "running";
  const and = (kind: string, payload: StructuredRunEvent["payload"] = {}) => ({
    run,
    events: [
      ...events,
      {
        run_id: run.id,
        seq: events.reduce((last, event) => Math.max(last, event.seq), 0) + 1,
        kind,
        timestamp: turn.finished_at || events.at(-1)?.timestamp || at,
        payload,
      },
    ],
  });
  switch (turn.state) {
    case "running":
      return events.length ? { run, events } : and("running");
    case "canceled":
      return status === "canceled" ? { run, events } : and("canceled");
    case "done":
      return turnIsOver(status) ? { run, events } : and("completed");
    default:
      return and("failed", { error: note });
  }
}

const stopperOf = ({ canceled_by: by }: SharedTurn, viewer: Viewer) =>
  !by ? "Someone" : by === viewer.id ? "You" : viewer.nameOf(by);

/** Turns are only built again when they changed. The words around them belong to who is looking. */
const built = new WeakMap<SharedTurn, { key: string; view: SharedTurnView }>();

function viewOf(
  turn: SharedTurn,
  chat: Pick<SharedChat, "id" | "title">,
  viewer: Viewer,
): SharedTurnView {
  const name = viewer.nameOf(turn.user_id);
  const agentName = engineDisplayName(turn.engine_id);
  const avatarVersion = viewer.avatarOf?.(turn.user_id);
  const key = JSON.stringify([viewer.id, name, avatarVersion]);
  const known = built.get(turn);
  if (known?.key === key) return known.view;
  const record = recordOf(turn, turnNote(turn, name));
  const result = buildStructuredTranscript({
    sessionId: chat.id,
    title: chat.title,
    viewerUserId: viewer.id,
    promptAuthor: { id: turn.user_id, name, role: "human" },
    ...record,
    defaultAssistant: {
      id: `engine:${turn.engine_id}`,
      name: agentName,
      role: "agent",
      engine: turn.engine_id,
    },
  });
  const mine = turn.user_id === viewer.id;
  const view: SharedTurnView = {
    turn,
    runId: record.run.id,
    items: result.turnItems,
    live: turn.state === "running",
    waiting:
      turn.state === "running" &&
      result.turnItems.some(
        (item) =>
          (item.type === "approval_request" && !item.answer && !terminalStatus(item.status)) ||
          (item.type === "input_request" && questionWaiting(item)),
      ),
    messages: result.conversation.messages.map((message) => ({
      ...message,
      ...(message.author && avatarVersion ? { author: { ...message.author, avatarVersion } } : {}),
      // Nobody sends someone else's message again under their own name.
      ...(message.role === "assistant" && !mine ? { retryable: false } : {}),
      ...(message.role === "assistant" && turn.state === "canceled"
        ? { stoppedBy: stopperOf(turn, viewer) }
        : {}),
    })),
  };
  built.set(turn, { key, view });
  return view;
}

/** Whether the agent of a turn stands still until someone answers it. */
export const turnWaits = (turn: SharedTurn, viewer: Viewer) =>
  viewOf(turn, { id: turn.chat_id, title: "" }, viewer).waiting;

/** A shared chat as the transcript shows it: every turn in the order it ran, each with who sent it. */
export function sharedConversation(
  chat: SharedChat,
  turns: readonly SharedTurn[],
  viewer: Viewer,
): { views: SharedTurnView[]; conversation: GlobalAiConversation | undefined } {
  const views = turns
    .filter(inChat)
    .sort((a, b) => turnTime(a) - turnTime(b) || a.id.localeCompare(b.id))
    .map((turn) => viewOf(turn, chat, viewer));
  const messages = views.flatMap((view) => view.messages);
  return {
    views,
    conversation: messages.length
      ? {
          id: chat.id,
          agentId: `engine:${views.at(-1)!.turn.engine_id}`,
          title: chat.title,
          createdAt: messages[0]!.createdAt,
          updatedAt: messages.at(-1)!.createdAt,
          messages,
          remote: true,
        }
      : undefined,
  };
}
