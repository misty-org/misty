import { mentionOf } from "@misty/agent-kit/bots/botMentions";
import { turnsConversation } from "@misty/agent-kit/conversation/turnsConversation";
import { isWakePrompt } from "@misty/agent-kit/conversation/wentOn";
import type { BotThreadRun } from "@misty/agent-kit/bots/botRuns";
import type { BotRecord } from "@features/agents/sessions";

/** What the owner sees of what was sent: for a mention, the message itself without the notes around it. */
export const shownPrompt = (prompt: string) => mentionOf(prompt)?.text ?? prompt;

/** Every turn of one of the Bot's conversations. */
export const buildBotThread = (
  bot: BotRecord,
  chatId: string,
  runs: readonly BotThreadRun[],
  viewerUserId: string,
) =>
  turnsConversation({
    conversationId: chatId,
    title: bot.name,
    viewer: { id: viewerUserId, name: "You" },
    agentId: bot.botId,
    turns: runs,
    runOf: ({ run }) => ({
      ...run,
      prompt: shownPrompt(run.prompt),
      // Only its owner writes in a Bot's conversation, and the background program starts these turns.
      by_itself: isWakePrompt(run.prompt),
    }),
  });
