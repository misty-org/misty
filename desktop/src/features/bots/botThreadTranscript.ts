import { mentionOf } from "@misty/agent-kit/bots/botMentions";
import { isWakePrompt } from "@misty/live/conversation/wentOn";
import type { BotThreadRun } from "@misty/agent-kit/bots/botRuns";
import {
  buildStructuredTranscript,
  type GlobalAiConversation,
  type GlobalAiMessage,
} from "@features/agents/transcript";
import type { BotRecord } from "@features/agents/sessions";

/** A finished turn this computer kept before Bots' threads were on the server. */
export interface SavedTurn {
  sessionId: string;
  turnSeq: number;
  userPrompt: string;
  assistantReply: string;
  createdAt: number;
}

/** Saved turns as the runs of the Bot's thread. */
export function savedTurnRuns(bot: BotRecord, saved: readonly SavedTurn[]): BotThreadRun[] {
  return saved.map((turn) => {
    const runId = `hist_${bot.sessionId}_${turn.turnSeq}`;
    const iso = new Date(turn.createdAt || Date.now()).toISOString();
    return {
      run: {
        id: runId,
        request_id: `hist_req_${turn.turnSeq}`,
        owner_user_id: bot.account || "local",
        actor_kind: "human",
        session_id: bot.sessionId,
        device_id: bot.deviceId ?? undefined,
        prompt: turn.userPrompt,
        created_at: iso,
      },
      requestId: `hist_req_${turn.turnSeq}`,
      events: [
        { run_id: runId, seq: 1, kind: "accepted", timestamp: iso, payload: {} },
        {
          run_id: runId,
          seq: 2,
          kind: "completed",
          timestamp: iso,
          payload: { text: turn.assistantReply },
        },
      ],
      nextSeq: 3,
      status: "completed",
    };
  });
}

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
