import type { SignedBotRecord } from "@misty/agent-kit/bots/botCardTypes";
import { askBotAboutMention, mentionMark } from "@misty/agent-kit/bots/botMentions";
import type { OwnerBotMention } from "@misty/agent-kit/bots/botsApi";
import { buildMessageSpans } from "@misty/live/spaces/messageList";
import { useBots } from "./botStore";
import { defaultChatId, type Chat, type Message, type Person } from "./chatTypes";
import { ownerServer } from "./ownerServer";
import { refusalInWords } from "./sendMessage";
import { signHostProof } from "./server";
import { readTurn } from "./turnReading";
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

/**
 * Has the Bots a message names prepare an answer, each in its chat. Nothing reaches the Space until the owner
 * reads the draft and posts it.
 */
export async function startBotMentions(chat: Chat, message: Message, people: Person[]) {
  const channel = chat.name ? `#${chat.name}` : people.filter((person) => !person.ownerId && chat.memberIds.includes(person.id)).map((person) => person.name).join(", ");
  const conversationId = chat.id === defaultChatId(chat.spaceId) ? undefined : chat.id;
  const failed: string[] = [];
  for (const bot of namedBots(message.text)) {
    try {
      await askBotAboutMention(ownerServer, signHostProof, bot, { spaceId: chat.spaceId, channel, messageId: message.id, conversationId, threadOf: message.threadOf, text: message.text });
    } catch (reason) {
      const said = refusalInWords(reason, bot.default_device_id);
      failed.push(`${bot.name} couldn’t start: ${said instanceof Error ? said.message : String(said)}`);
    }
  }
  if (failed.length) throw new Error(failed.join(" "));
}

/** What the Bot wrote in its chat for a message that named it. */
export function botDraftOf(chat: Conversation | undefined, mention: OwnerBotMention | undefined) {
  if (!mention) return undefined;
  const mark = mentionMark(mention.source_message_id);
  const turn = chat?.turns.findLast((item) => item.run.prompt.includes(mark));
  if (!turn) return undefined;
  const { live, reply } = readTurn(turn);
  return { live, text: reply?.content.trim() ?? "" };
}
