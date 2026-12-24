import type { BotThreadRun } from "@misty/work/bots/bot_runs";
import {
  buildStructuredTranscript,
  type GlobalAiConversation,
  type GlobalAiMessage,
} from "@/features/agents/transcript";
import type { BotRecord } from "@/features/sessions";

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

/** Every run of the Bot's continuous thread as one conversation. */
export function buildBotThread(
  bot: BotRecord,
  runs: readonly BotThreadRun[],
  viewerUserId: string,
) {
  const perRun = runs.map((entry) => ({
    entry,
    result: buildStructuredTranscript({
      sessionId: bot.sessionId,
      title: bot.name,
      viewerUserId,
      promptAuthor: {
        id: viewerUserId,
        name: "You",
        role: "human",
      },
      run: entry.run,
      events: entry.events,
      defaultAssistant: {
        id: bot.botId,
        name: bot.name,
        role: "bot",
        engine: bot.provider,
      },
    }),
  }));

  const messages: GlobalAiMessage[] = [];
  for (const item of perRun) {
    messages.push(...item.result.conversation.messages);
  }

  const firstCreated = perRun[0]?.result.conversation.createdAt ?? new Date(0).toISOString();
  const lastUpdated = perRun[perRun.length - 1]?.result.conversation.updatedAt ?? firstCreated;

  const conversation: GlobalAiConversation | undefined = messages.length
    ? {
        id: bot.sessionId,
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
