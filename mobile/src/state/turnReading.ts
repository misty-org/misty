import { buildStructuredTranscript } from "@misty/agent-kit/bots/structuredTranscript";
import { continuationEvent } from "@misty/agent-kit/conversation/continuationEvent";
import { visibleConversationContent } from "@misty/agent-kit/conversation/conversationTurns";
import { currentFailureWords, splitFailure } from "@misty/agent-kit/conversation/failureSummary";
import { splitReplyQuote } from "@misty/agent-kit/conversation/replyQuote";
import { wentOn } from "@misty/agent-kit/conversation/wentOn";
import {
  turnIsOver,
  turnStartedAt,
  type ConversationTurn,
} from "@misty/agent-kit/conversation/savedTurns";
import { turnLine } from "@misty/agent-kit/conversation/turnLine";
import { splitUnfinished } from "@misty/agent-kit/progress/unfinished";
import { answerOf, seedItems } from "@misty/agent-kit/turns/turnItems";
import { turnBody } from "@misty/agent-kit/turns/turnBody";
import { turnView } from "@misty/agent-kit/turns/turnView";
import type { RunState } from "@misty-ui/mobile";
import type { Conversation } from "./types";

function read(turn: ConversationTurn) {
  const over = turnIsOver(turn.status);
  const { turnItems, conversation } = buildStructuredTranscript({
    sessionId: turn.run.session_id,
    title: "",
    viewerUserId: turn.run.owner_user_id,
    run: turn.run,
    events: turn.events,
  });
  const [asked, reply] = conversation.messages;
  const view = turnView({ ...seedItems(turnItems), ended: over });
  const body = turnBody(turnItems);
  const byItself = asked?.source === "by_itself";
  /** Empty for a turn that nobody typed, so nobody is offered to ask it again. */
  const prompt = byItself ? "" : visibleConversationContent(asked?.content ?? "", "user");
  const content = reply?.content ?? "";
  const failure = turn.status === "failed" ? currentFailureWords(splitFailure(content).reason) : "";
  return {
    id: turn.run.id,
    status: turn.status,
    live: !over,
    at: turnStartedAt(turn),
    /** Misty's own nudges to the agent are not something the person said. */
    said: byItself || continuationEvent(prompt) ? undefined : splitReplyQuote(prompt),
    /** Why the chat went on without the person. */
    wentOn: byItself ? wentOn(asked?.content ?? "") : undefined,
    files: asked?.attachments,
    prompt,
    view,
    body,
    answer: answerOf(turnItems),
    failure,
    /** What it used and how long it took. */
    reply,
    remaining: over && turn.status !== "completed" ? splitUnfinished(content).remaining : [],
    line: turnLine(view, turn.status, content, body),
  };
}

export type TurnReading = ReturnType<typeof read>;

const known = new WeakMap<ConversationTurn, TurnReading>();

/** What a turn holds, worked out once for each version of it. */
export function readTurn(turn: ConversationTurn): TurnReading {
  const reading = known.get(turn) ?? read(turn);
  known.set(turn, reading);
  return reading;
}

const states: Record<string, RunState> = {
  needs_you: "waiting",
  running: "working",
  working: "working",
  failed: "failed",
  completed: "done",
};

/** Nothing is finished while a message still waits for its computer. */
export const stateOf = (conversation: Conversation): RunState => {
  const state = states[conversation.status] ?? "idle";
  return state === "done" && conversation.queued.length ? "idle" : state;
};

/** Until its turns were read. */
const unreadWords: Partial<Record<RunState, string>> = {
  waiting: "Needs you",
  working: "Working",
  failed: "Didn’t finish",
  done: "Finished",
};

/** What the conversation is at, for its row in a list. */
export function lineOf(conversation: Conversation, computer?: string): string {
  const waiting = conversation.queued.length;
  if (waiting)
    return `${waiting === 1 ? "A message waits" : `${waiting} messages wait`} for ${computer ?? "its computer"}`;
  const last = conversation.turns.at(-1);
  if (last) return readTurn(last).line;
  return conversation.loaded ? "Nothing here yet" : (unreadWords[stateOf(conversation)] ?? "");
}
