import type { ServerRequest } from "@misty/live/conversation/conversationsApi";
import type { HostConnectionPort } from "../host/hostConnection";
import { sendQueuedMessage } from "../host/queuedMessages";
import { openBotConversation } from "./botConversations";
import { createSpaceBotMention, type OwnerBotMention } from "./botsApi";

export interface MentionToAnswer {
  spaceId: string;
  /** The channel's name, or the people in a direct message. */
  channel: string;
  messageId: string;
  conversationId?: string;
  threadOf?: string;
  text: string;
}

/** Tells which turn of the Bot answers which message, wherever it was started. */
export const mentionMark = (messageId: string) => `Space message ID: ${messageId}`;

export const mentionPrompt = (mention: MentionToAnswer) =>
  [
    `Space mention in ${mention.channel} (Space ${mention.spaceId}).`,
    mentionMark(mention.messageId),
    ...(mention.threadOf ? [`Thread message ID: ${mention.threadOf}`] : []),
    "Prepare a concise private draft reply for the owner to review and post as themselves.",
    "Never post directly to the Space.",
    "",
    mention.text.trim(),
  ].join("\n");

/** The message a turn answers, read back from what the Bot was sent. */
export function mentionOf(
  prompt: string,
): { messageId: string; channel: string; text: string } | null {
  const [head = "", mark = "", ...rest] = prompt.split("\n");
  const channel = /^Space mention in (.*) \(Space [^)]*\)\.$/.exec(head)?.[1];
  const messageId = mark.startsWith(mentionMark("")) ? mark.slice(mentionMark("").length) : "";
  if (!channel || !messageId) return null;
  return { channel, messageId, text: rest.slice(rest.indexOf("") + 1).join("\n") };
}

/**
 * Has the owner's Bot prepare an answer to a message that named it, in its chat. Nothing reaches the Space until the
 * owner reads the draft and posts it.
 */
export async function askBotAboutMention(
  request: ServerRequest,
  sign: HostConnectionPort["sign"],
  bot: { id: string; name: string; default_device_id: string | null },
  mention: MentionToAnswer,
): Promise<{ mention: OwnerBotMention; chatId: string }> {
  if (!bot.default_device_id)
    throw new Error(`${bot.name} has no computer. Choose one in its settings.`);
  const { mention: record } = await createSpaceBotMention(request, {
    spaceId: mention.spaceId,
    messageId: mention.messageId,
    botId: bot.id,
    conversationId: mention.conversationId,
  });
  const chat = await openBotConversation(request, bot.id);
  await sendQueuedMessage(request, sign, {
    op: "bot.message",
    computerId: bot.default_device_id,
    args: { session: chat.id, bot_id: bot.id, text: mentionPrompt(mention) },
  });
  return { mention: record, chatId: chat.id };
}
