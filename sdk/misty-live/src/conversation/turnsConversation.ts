import {
  buildStructuredTranscript,
  type StructuredApprovalRecord,
  type StructuredTranscriptResult,
} from "@misty/agent-kit/bots/structuredTranscript";
import type { GlobalAiConversation } from "./conversationTypes";
import { turnIsOver, type ConversationTurn } from "./savedTurns";

export interface TurnsConversationInput<T extends ConversationTurn> {
  conversationId: string;
  title: string;
  viewer: { id: string; name: string };
  agent: { id: string; name: string; engine: string };
  turns: readonly T[];
}

export interface TurnsConversation<T extends ConversationTurn> {
  perTurn: { turn: T; result: StructuredTranscriptResult }[];
  conversation: GlobalAiConversation | undefined;
  approvals: StructuredApprovalRecord[];
  pendingApprovals: StructuredApprovalRecord[];
}

const turnTranscriptCache = new WeakMap<
  ConversationTurn,
  { key: string; result: StructuredTranscriptResult }
>();

/** The messages, steps and open questions of a conversation's turns, as every app shows them. */
export function turnsConversation<T extends ConversationTurn>({
  conversationId,
  title,
  viewer,
  agent,
  turns,
}: TurnsConversationInput<T>): TurnsConversation<T> {
  const baseKey = `${conversationId}\0${title}\0${viewer.id}\0${viewer.name}\0${agent.id}\0${agent.name}\0${agent.engine}`;
  const perTurn = turns.map((turn) => {
    const key = `${baseKey}\0${turn.run.id}\0${turn.status}\0${turn.events.length}`;
    const cached = turnTranscriptCache.get(turn);
    if (cached && cached.key === key) {
      return { turn, result: cached.result };
    }
    const result = buildStructuredTranscript({
      sessionId: conversationId,
      title,
      viewerUserId: viewer.id,
      promptAuthor: { ...viewer, role: "human" },
      run: turn.run,
      events: turn.events,
      defaultAssistant: { ...agent, role: "agent" },
    });
    turnTranscriptCache.set(turn, { key, result });
    return { turn, result };
  });
  const messages = perTurn.flatMap(({ result }) => result.conversation.messages);
  const approvals = perTurn.flatMap(({ result }) => result.approvals);
  const createdAt = perTurn[0]?.result.conversation.createdAt ?? new Date(0).toISOString();
  return {
    perTurn,
    conversation: messages.length
      ? {
          id: conversationId,
          agentId: agent.id,
          title,
          createdAt,
          updatedAt: perTurn.at(-1)?.result.conversation.updatedAt ?? createdAt,
          messages,
          remote: true,
        }
      : undefined,
    approvals,
    pendingApprovals: perTurn.flatMap(({ turn, result }) =>
      turnIsOver(turn.status) ? [] : result.approvals.filter(({ status }) => status === "pending"),
    ),
  };
}

/** A conversation's title: the name it was given, or its first request when it still has its agent's name. */
export function conversationTitle(
  name: string | undefined,
  agentName: string,
  turns: readonly ConversationTurn[],
): string {
  const given = name?.trim();
  if (given && given.toLowerCase() !== agentName.trim().toLowerCase()) return given;
  const request = turns
    .find(({ run }) => !run.by_itself)
    ?.run.prompt.split("\n")
    .find((line) => line.trim());
  const words = request?.replace(/\s+/g, " ").trim() ?? "";
  return words.length > 80 ? `${words.slice(0, 79).trimEnd()}…` : words || agentName;
}
