import { engineDisplayName } from "@features/agents/engineCatalog";
import {
  buildStructuredTranscript,
  type StructuredRunDescriptor,
  type StructuredRunEvent,
} from "@misty/agent-kit/bots/structuredTranscript";
import type { GlobalAiConversation } from "@misty/agent-kit/conversation/conversationTypes";
import { splitReplyQuote, withReplyQuote } from "@misty/agent-kit/conversation/replyQuote";
import { turnIsOver } from "@misty/agent-kit/conversation/savedTurns";
import type { Item } from "@misty/agent-kit/turns/turnItemTypes";
import { terminalStatus } from "@misty/agent-kit/turns/turnItems";
import { questionWaiting } from "@misty/agent-kit/turns/turnView";
import {
  turnNote,
  turnTime,
  type SharedChat,
  type SharedTurn,
} from "@misty/together/sharedWorkspaces";
import { withSharedQuestionAnswers } from "@misty/together/sharedQuestions";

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
function recordOf(turn: SharedTurn, note: string, replyQuote?: string) {
  const at = startedAt(turn);
  const saved = turn.turn;
  const rawPrompt = turn.text || saved?.run.prompt || "";
  const prompt =
    replyQuote && !splitReplyQuote(rawPrompt).quote
      ? withReplyQuote(replyQuote, rawPrompt)
      : rawPrompt;
  const files = turn.attachments?.length
    ? turn.attachments.map(({ name, mime, size }) => ({ name, mime, size }))
    : saved?.run.files;
  const run: StructuredRunDescriptor = {
    ...saved?.run,
    id: saved?.run.id ?? turn.id,
    owner_user_id: turn.user_id,
    session_id: turn.chat_id,
    prompt,
    ...(files?.length ? { files } : {}),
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

function replyExcerptFor(
  turn: SharedTurn,
  byId: ReadonlyMap<string, SharedTurn>,
  viewer: Viewer,
): string | undefined {
  if (!turn.reply_to_turn_id) return undefined;
  const target = byId.get(turn.reply_to_turn_id);
  if (!target) return undefined;
  const author = target.user_id === viewer.id ? "You" : viewer.nameOf(target.user_id);
  const body = splitReplyQuote(target.text || "")
    .body.replace(/\s+/g, " ")
    .trim();
  const clipped = body.length > 140 ? `${body.slice(0, 140).trimEnd()}…` : body;
  return clipped ? `${author}: ${clipped}` : author;
}

function viewOf(
  turn: SharedTurn,
  chat: Pick<SharedChat, "id" | "title">,
  viewer: Viewer,
  replyQuote?: string,
): SharedTurnView {
  const name = viewer.nameOf(turn.user_id);
  const agentName = engineDisplayName(turn.engine_id);
  const avatarVersion = viewer.avatarOf?.(turn.user_id);
  const key = JSON.stringify([
    viewer.id,
    name,
    avatarVersion,
    replyQuote ?? "",
    turn.question_answers?.map((qa) => `${qa.request_id}:${qa.answered_by_user_id}`) ?? [],
  ]);
  const known = built.get(turn);
  if (known?.key === key) return known.view;
  const record = recordOf(turn, turnNote(turn, name), replyQuote);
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
  const items = withSharedQuestionAnswers(result.turnItems, turn.question_answers);
  const mine = turn.user_id === viewer.id;
  const view: SharedTurnView = {
    turn,
    runId: record.run.id,
    items,
    live: turn.state === "running",
    waiting:
      turn.state === "running" &&
      items.some(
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
  const byId = new Map(turns.map((turn) => [turn.id, turn]));
  const views = turns
    .filter(inChat)
    .sort((a, b) => turnTime(a) - turnTime(b) || a.id.localeCompare(b.id))
    .map((turn) => viewOf(turn, chat, viewer, replyExcerptFor(turn, byId, viewer)));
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
