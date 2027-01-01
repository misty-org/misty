import { typeOfName } from "@misty/core/files/fileKinds";
import { claimedWork } from "@misty/live/spaces/claimedWork";
import type { SpaceMessage } from "@misty/live/spaces/messageTypes";
import { defaultChatId, type Message } from "./chatTypes";

const known = new WeakMap<SpaceMessage, Message>();

function read(row: SpaceMessage): Message {
  const names = row.content.flatMap((span) => {
    if (span.type !== "mention") return [];
    const id = "user_id" in span ? span.user_id : "role_id" in span ? span.role_id : "agent_id" in span ? span.agent_id : undefined;
    return [{ id, name: span.label }];
  });
  return {
    id: row.id,
    spaceId: row.space_id,
    chatId: row.conversation_id || defaultChatId(row.space_id),
    seq: row.seq,
    authorId: row.sender_user_id,
    authorName: row.sender?.display_name || row.sender_name || "Someone",
    bySystem: row.sender_kind === "system" || undefined,
    claim: claimedWork(row),
    at: Date.parse(row.created_at) || 0,
    text: row.content
      .map((span) => (span.type === "text" ? span.text : span.type === "mention" ? `@${span.label}` : span.url))
      .join(""),
    mentions: names,
    replyTo: row.reply_to_message_id || undefined,
    threadOf: row.thread_root_id || undefined,
    replies: row.reply_count ?? 0,
    reactions: (row.reactions ?? []).map(({ emoji, count, reacted_by_me }) => ({ emoji, count, mine: Boolean(reacted_by_me) })),
    edited: Boolean(row.edited_at) || undefined,
    attachments: (row.attachments ?? []).map(({ id, display_name: name }) => ({ id, name, mime: typeOfName(name), size: 0 })),
    library: (row.artifacts ?? []).map(({ id, name, size }) => ({ id, name: name ?? "", size })),
    sending: row.local_delivery_state,
  };
}

/** A message of the server as the phone draws it, worked out once for each version of it. */
export function messageOf(row: SpaceMessage): Message {
  const message = known.get(row) ?? read(row);
  known.set(row, message);
  return message;
}
