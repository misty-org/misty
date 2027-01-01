import type { ServerRequest } from "@misty/live/conversation/conversationsApi";
import type { HostConnectionPort } from "../host/hostConnection";
import { sendQueuedMessage } from "../host/queuedMessages";
import type { BotExchangeKind, BotGroupMessageRecord, BotGroupRecord } from "./botExchangeTypes";
import { createBotExchangesApi } from "./botExchangesApi";
import { openBotConversation, startGroupConversation } from "./botConversations";

interface Bot {
  id: string;
  name: string;
  default_device_id: string | null;
}

function computerOf(bot: Bot): string {
  if (bot.default_device_id) return bot.default_device_id;
  throw new Error(`${bot.name} has no computer. Choose one in its settings.`);
}

export const errandPrompt = (
  kind: BotExchangeKind,
  to: { id: string; name: string },
  text: string,
) =>
  [
    kind === "ask"
      ? `Ask my Bot "${to.name}" (Bot ID ${to.id}) the question below with bots_ask, and tell me what it says.`
      : `Hand the job below to my Bot "${to.name}" (Bot ID ${to.id}) with bots_delegate, and tell me here how it went.`,
    "",
    text.trim(),
  ].join("\n");

/**
 * Has one Bot ask another something or hand it a job. The Bot does it itself, in its own chat, so what it may do holds
 * here too and the answer has somewhere to go.
 */
export async function sendBotToBot(
  request: ServerRequest,
  sign: HostConnectionPort["sign"],
  {
    kind,
    from,
    to,
    text,
  }: { kind: BotExchangeKind; from: Bot; to: Pick<Bot, "id" | "name">; text: string },
): Promise<{ chatId: string }> {
  const computerId = computerOf(from);
  const chat = await openBotConversation(request, from.id);
  await sendQueuedMessage(request, sign, {
    op: "bot.message",
    computerId,
    args: { session: chat.id, bot_id: from.id, text: errandPrompt(kind, to, text) },
  });
  return { chatId: chat.id };
}

/**
 * Says something in a group of the person's Bots. The Bot it is meant for works on it in its own conversation for the
 * group, and the server posts what it reports in the group. Without one it is a note the Bots read later.
 */
export async function sayInBotGroup(
  request: ServerRequest,
  sign: HostConnectionPort["sign"],
  { group, bot, text }: { group: BotGroupRecord; bot?: Bot; text: string },
): Promise<BotGroupMessageRecord> {
  const body = text.trim();
  if (bot) {
    const computerId = computerOf(bot);
    const chat = await startGroupConversation(request, { group_id: group.id, bot_id: bot.id });
    // The Bot first: a computer that is off says no here, and then nothing stands in the group unanswered.
    await sendQueuedMessage(request, sign, {
      op: "bot.message",
      computerId,
      args: { session: chat.id, bot_id: bot.id, text: body, group_id: group.id },
    });
  }
  return createBotExchangesApi(request).sendGroupMessage(group.id, {
    body,
    ...(bot ? { target_bot_id: bot.id } : {}),
  });
}
