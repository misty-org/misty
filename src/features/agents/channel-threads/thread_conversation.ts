import type {
  GlobalAiConversation,
  GlobalAiMessage,
  MessageAuthor,
} from "@/features/agents/conversations/state/conversation_types";
import type { ThreadEntry } from "./thread_store";
import type {
  AgentThreadMessageRow,
  AgentThreadRow,
  OpenedMessage,
  TurnBody,
} from "./thread_types";

export function isActiveStoredTurn(
  row: Pick<AgentThreadMessageRow, "id" | "reply_to">,
  turn: Pick<TurnBody, "done">,
  thread: Pick<AgentThreadRow, "lease_user_id" | "active_turn_id" | "run_message_id"> | undefined,
): boolean {
  if (turn.done || !thread?.lease_user_id) return false;
  if (thread.active_turn_id) return row.id === thread.active_turn_id;
  if (thread.run_message_id && row.reply_to) return row.reply_to === thread.run_message_id;
  return true;
}
import { threadPositions } from "./thread_moves";
import { blankTurnMessage } from "./turn_reducer";

export interface ThreadPeople {
  me: string;
  nameOf(userId: string | null | undefined): string;
  versionOf(userId: string): number | undefined;
}

const unreadable = "This message couldn't be opened on this device.";

function author(people: ThreadPeople, userId: string): MessageAuthor {
  return {
    id: userId,
    name: people.nameOf(userId),
    mine: userId === people.me,
    avatarVersion: people.versionOf(userId),
  };
}

function runnerName(people: ThreadPeople, userId: string | null | undefined) {
  return userId && userId !== people.me ? people.nameOf(userId) : undefined;
}

function personMessage(
  message: OpenedMessage,
  people: ThreadPeople,
  pinnedAt: string | undefined,
): GlobalAiMessage {
  return {
    id: message.nonce,
    role: "user",
    mode: "ask",
    content: message.failed ? unreadable : (message.text ?? ""),
    createdAt: message.row.created_at,
    state: "completed",
    author: author(people, message.row.sender_user_id),
    ...(pinnedAt ? { pinnedAt } : {}),
  };
}

function storedTurn(
  message: OpenedMessage,
  thread: AgentThreadRow | undefined,
  people: ThreadPeople,
  pinnedAt: string | undefined,
): GlobalAiMessage {
  const row = message.row;
  const runner = row.runner_user_id ?? row.sender_user_id;
  const base = blankTurnMessage(message.nonce, row.created_at);
  if (message.failed || !message.turn)
    return { ...base, content: unreadable, state: "failed", retryable: false };
  const turn = message.turn;
  const orphaned = !turn.done && !isActiveStoredTurn(row, turn, thread);
  const stopper = row.stopped_by ?? (turn.message.state === "canceled" ? runner : null);
  return {
    ...base,
    ...turn.message,
    id: message.nonce,
    role: "assistant",
    invocationId: turn.invocationId || undefined,
    progress: turn.message.progress ?? [],
    runBy: runnerName(people, runner),
    stoppedBy: stopper && stopper !== people.me ? people.nameOf(stopper) : undefined,
    ...(orphaned
      ? {
          state: "failed" as const,
          retryable: false,
          content: turn.message.content || "This turn stopped before it finished.",
        }
      : {}),
    ...(pinnedAt ? { pinnedAt } : {}),
  };
}

function reportMessage(message: OpenedMessage, pinnedAt: string | undefined): GlobalAiMessage {
  return {
    ...blankTurnMessage(message.nonce, message.row.created_at),
    content: message.failed ? unreadable : (message.text ?? ""),
    state: "completed",
    activity: undefined,
    retryable: false,
    ...(pinnedAt ? { pinnedAt } : {}),
  };
}

export function threadConversation(
  entry: ThreadEntry,
  thread: AgentThreadRow | undefined,
  agentId: string,
  title: string,
  people: ThreadPeople,
): GlobalAiConversation {
  const messages: GlobalAiMessage[] = [];
  const shownLive = new Set<string>();
  const { unshown } = threadPositions(entry.messages);
  for (const message of entry.messages) {
    // Discussion is interleaved by the channel view. It must never become
    // a user prompt, assistant step, or candidate for retry.
    if (message.row.kind === "comment" || unshown.has(message.row.id)) continue;
    const pinnedAt = entry.pins[message.row.id];
    if (message.row.kind === "person") {
      messages.push(personMessage(message, people, pinnedAt));
      continue;
    }
    if (message.row.kind === "report") {
      messages.push(reportMessage(message, pinnedAt));
      continue;
    }
    const live = entry.live[message.nonce];
    if (
      live &&
      (live.mine || (message.turn && isActiveStoredTurn(message.row, message.turn, thread)))
    ) {
      shownLive.add(live.nonce);
      messages.push({
        ...live.message,
        runBy: runnerName(people, live.userId),
        ...(pinnedAt ? { pinnedAt } : {}),
      });
      continue;
    }
    messages.push(storedTurn(message, thread, people, pinnedAt));
  }
  for (const live of Object.values(entry.live)) {
    if (shownLive.has(live.nonce)) continue;
    const at = live.replyTo
      ? messages.findIndex((message) =>
          entry.messages.some(
            (opened) => opened.row.id === live.replyTo && opened.nonce === message.id,
          ),
        )
      : -1;
    const shown = { ...live.message, runBy: runnerName(people, live.userId) };
    if (at >= 0) messages.splice(at + 1, 0, shown);
    else messages.push(shown);
  }
  for (const pending of entry.pending)
    messages.push({
      id: pending.nonce,
      role: "user",
      mode: "ask",
      content: pending.text,
      createdAt: pending.createdAt,
      state: pending.failed ? "failed" : "completed",
      author: author(people, people.me),
    });
  const newest = messages[messages.length - 1]?.createdAt ?? thread?.updated_at ?? "";
  return {
    id: entry.place.threadId,
    agentId,
    title,
    createdAt: thread?.created_at ?? newest,
    updatedAt: newest,
    messages,
    hasOlderMessages: entry.hasOlder,
    remote: true,
  };
}
