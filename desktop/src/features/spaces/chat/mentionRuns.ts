import { notify } from "@misty-ui/desktop";
import { askBotAboutMention } from "@misty/agent-kit/bots/botMentions";
import type { MentionableAgent } from "@misty/live/spaces/messageList";
import { apiRequest } from "@api/client/request";
import { signHostRequest } from "@features/account/remoteDevices";
import { useBotsStore } from "@features/agents/sessions";
import type { SpaceMessage } from "@features/spaces/api/dto/entities";
import { errorText } from "@shared/lib/format";
import { requestOpenRoute } from "@shared/lib/openRoute";
import { mentionedAgents } from "./mentionedAgents";

const wordsOf = (message: SpaceMessage) =>
  message.content
    .map((span) =>
      span.type === "text" ? span.text : span.type === "mention" ? `@${span.label}` : span.label,
    )
    .join("");

/**
 * Has the Bots a sent message names prepare an answer, each in its chat. Only the person's own Bots can be named, and
 * nothing reaches the Space until the person reads the draft and posts it.
 */
export async function startBotMentions(
  message: SpaceMessage,
  place: { channel: string; agents: readonly MentionableAgent[]; userId: string },
): Promise<void> {
  for (const { agent_id } of mentionedAgents(message.content, place.agents, place.userId)) {
    const bot = useBotsStore.getState().botsById[agent_id];
    if (!bot) continue;
    try {
      const { chatId } = await askBotAboutMention(
        apiRequest,
        signHostRequest,
        { id: bot.botId, name: bot.name, default_device_id: bot.defaultDeviceId },
        {
          spaceId: message.space_id,
          channel: place.channel,
          messageId: message.id,
          conversationId: message.conversation_id,
          threadOf: message.thread_root_id,
          text: wordsOf(message),
        },
      );
      const route = `/bots?${new URLSearchParams({ bot: bot.botId, chat: chatId }).toString()}`;
      notify({
        message: `${bot.name} is writing a reply for you to check`,
        action: { label: "Open", onSelect: () => requestOpenRoute(route) },
      });
    } catch (error) {
      notify({ tone: "error", message: `${bot.name} couldn’t start: ${errorText(error)}` });
    }
  }
}
