import { mentionOf } from "@misty/agent-kit/bots/botMentions";
import { isWakePrompt } from "@misty/agent-kit/conversation/wentOn";
import type { BotThreadRun } from "@misty/agent-kit/bots/botRuns";
import {
  buildStructuredTranscript,
  type GlobalAiConversation,
  type GlobalAiMessage,
} from "@features/agents/transcript";
import type { BotRecord } from "@features/agents/sessions";

/** What the owner sees of what was sent: for a mention, the message itself without the notes around it. */
export const shownPrompt = (prompt: string) => mentionOf(prompt)?.text ?? prompt;

const botTurnCache = new WeakMap<
  BotThreadRun,
  { key: string; result: ReturnType<typeof buildStructuredTranscript> }
>();

/** Every turn of one of the Bot's conversations. */
export function buildBotThread(
  bot: BotRecord,
  chatId: string,
  runs: readonly BotThreadRun[],
  viewerUserId: string,
) {
  const baseKey = `${chatId}\0${bot.botId}\0${bot.name}\0${bot.provider}\0${viewerUserId}`;
  const perRun = runs.map((entry) => {
    const key = `${baseKey}\0${entry.run.id}\0${entry.status}\0${entry.events.length}`;
    const cached = botTurnCache.get(entry);
    if (cached && cached.key === key) {
      return { entry, result: cached.result };
    }
    const result = buildStructuredTranscript({
      sessionId: chatId,
      title: bot.name,
      viewerUserId,
      promptAuthor: {
        id: viewerUserId,
        name: "You",
        role: "human",
      },
      run: {
        ...entry.run,
        prompt: shownPrompt(entry.run.prompt),
        // Only its owner writes in a Bot's conversation, and the background program starts these turns.
        by_itself: isWakePrompt(entry.run.prompt),
      },
      events: entry.events,
      defaultAssistant: {
        id: bot.botId,
        name: bot.name,
        role: "bot",
        engine: bot.provider,
      },
    });
    botTurnCache.set(entry, { key, result });
    return { entry, result };
  });

  const messages: GlobalAiMessage[] = [];
  for (const item of perRun) {
    messages.push(...item.result.conversation.messages);
  }

  const firstCreated = perRun[0]?.result.conversation.createdAt ?? new Date(0).toISOString();
  const lastUpdated = perRun[perRun.length - 1]?.result.conversation.updatedAt ?? firstCreated;

  const conversation: GlobalAiConversation | undefined = messages.length
    ? {
        id: chatId,
        agentId: bot.botId,
        title: bot.name,
        createdAt: firstCreated,
        updatedAt: lastUpdated,
        messages,
        remote: true,
      }
    : undefined;

  return { perRun, conversation };
}
