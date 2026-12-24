import type { SignedBotRecord } from "@misty/work/bots/bot_card_types";
import { createSpaceBotMention, type OwnerBotMention } from "@misty/work/bots/bots_api";
import { sendQueuedMessage } from "@misty/work/host/queued_messages";
import { buildMessageSpans } from "@misty/work/spaces/message_list";
import { useBots } from "./bot_store";
import { defaultChatId, type Chat, type Message, type Person } from "./chat_types";
import { ownerServer } from "./owner_server";
import { server, signHostProof } from "./server";
import { readTurn } from "./turn_reading";
import type { Conversation } from "./types";

/** The person's own Bots a message names. */
function namedBots(text: string): SignedBotRecord[] {
  const { bots } = useBots.getState();
  const mine = bots.filter((bot) => !bot.disabled_at);
  if (!mine.length || !text.includes("@")) return [];
  const spans = buildMessageSpans(text, [], mine.map((bot) => ({ agent_id: bot.id, agent_name: bot.name })));
  const ids = new Set(spans.flatMap((span) => (span.type === "mention" && "agent_id" in span ? [span.agent_id] : [])));
  return mine.filter((bot) => ids.has(bot.id));
}

/** Tells which run of the Bot answers which message, wherever it was started. */
const messageMark = (id: string) => `Space message ID: ${id}`;

/**
 * Has the Bots a message names prepare an answer on their own computers. A Bot whose computer is asleep
 * starts once it wakes. Nothing reaches the Space until the owner reads the draft and posts it.
 */
export async function startBotMentions(chat: Chat, message: Message, people: Person[]) {
  const channel = chat.name ? `#${chat.name}` : people.filter((person) => !person.ownerId && chat.memberIds.includes(person.id)).map((person) => person.name).join(", ");
  const conversationId = chat.id === defaultChatId(chat.spaceId) ? undefined : chat.id;
  const failed: string[] = [];
  for (const bot of namedBots(message.text)) {
    try {
      await createSpaceBotMention(ownerServer, { spaceId: chat.spaceId, messageId: message.id, botId: bot.id, conversationId });
      if (!bot.default_device_id) throw new Error("it has no computer yet. Choose one on its page.");
      await sendQueuedMessage(server, signHostProof, {
        computerId: bot.default_device_id,
        op: "bot.message",
        args: {
          session: bot.thread_id,
          provider: bot.provider,
          text: [
            `Space mention in ${channel} (Space ${chat.spaceId}).`,
            messageMark(message.id),
            ...(message.threadOf ? [`Thread message ID: ${message.threadOf}`] : []),
            "Prepare a concise private draft reply for the owner to review and post as themselves.",
            "Never post directly to the Space.",
            "",
            message.text,
          ].join("\n"),
        },
      });
    } catch (reason) {
      failed.push(`${bot.name} couldn’t start: ${reason instanceof Error ? reason.message : String(reason)}`);
    }
  }
  if (failed.length) throw new Error(failed.join(" "));
}

/** What the Bot wrote in its thread for a message that named it. */
export function botDraftOf(thread: Conversation | undefined, mention: OwnerBotMention | undefined) {
  const turn = mention && thread?.turns.findLast((item) => item.run.prompt.includes(messageMark(mention.source_message_id)));
  if (!turn) return undefined;
  const { live, reply } = readTurn(turn);
  return { live, text: reply?.content.trim() ?? "" };
}
