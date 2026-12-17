import { conversationTurns } from "@/features/agents/conversations/view/conversation_turns";
import { timelineItems } from "@/features/agents/conversations/view/navigation/timeline_items";
import { threadConversation, type ThreadPeople } from "./thread_conversation";
import type { ThreadEntry } from "./thread_store";
import type { AgentThreadRow, OpenedMessage } from "./thread_types";
import { ThreadMessage } from "./ThreadMessage";

export function threadTranscript(
  entry: ThreadEntry | undefined,
  thread: AgentThreadRow | undefined,
  agentId: string,
  title: string,
  people: ThreadPeople,
) {
  const conversation = entry && threadConversation(entry, thread, agentId, title, people);
  const messages = conversation?.messages ?? [];
  const timeline = timelineItems(messages);
  const size = messages.length;
  if (!entry?.messages.some((message) => message.row.kind === "comment"))
    return { conversation, timeline, size, comments: undefined };

  // Preserve T3's turn grouping and rewind boundary. Anchor discussion to
  // the last visible row in server sequence, including before the first turn.
  const visible = new Set(
    conversationTurns(messages).flatMap((turn) => [turn.prompt?.id, turn.answer?.id]),
  );
  const rows = new Map<string | undefined, OpenedMessage[]>();
  let after: string | undefined;
  let count = 0;
  for (const message of entry.messages) {
    if (message.row.kind === "comment") {
      const list = rows.get(after) ?? [];
      list.push(message);
      rows.set(after, list);
      count++;
    } else if (visible.has(message.nonce)) after = message.nonce;
  }
  const comments = (id?: string) =>
    rows
      .get(id)
      ?.map((message) => <ThreadMessage key={message.row.id} message={message} people={people} />);
  return { conversation, timeline, size: size + count, comments };
}
