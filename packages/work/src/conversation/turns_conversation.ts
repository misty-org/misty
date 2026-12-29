import {
  buildStructuredTranscript,
  type StructuredApprovalRecord,
  type StructuredTranscriptResult,
} from "../bots/structured_transcript";
import type { GlobalAiConversation } from "./conversation_types";
import { turnIsOver, type ConversationTurn } from "./saved_turns";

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

/** The messages, steps and open questions of a conversation's turns, as every app shows them. */
export function turnsConversation<T extends ConversationTurn>({
  conversationId,
  title,
  viewer,
  agent,
  turns,
}: TurnsConversationInput<T>): TurnsConversation<T> {
  const perTurn = turns.map((turn) => ({
    turn,
    result: buildStructuredTranscript({
      sessionId: conversationId,
      title,
      viewerUserId: viewer.id,
      promptAuthor: { ...viewer, role: "human" },
      run: turn.run,
      events: turn.events,
      defaultAssistant: { ...agent, role: "agent" },
    }),
  }));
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
