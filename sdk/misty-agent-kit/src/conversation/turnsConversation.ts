import {
  buildStructuredTranscript,
  type StructuredRunDescriptor,
  type StructuredRunEvent,
  type StructuredTranscriptResult,
} from "../bots/structuredTranscript";
import type { GlobalAiConversation } from "./conversationTypes";
import type { ConversationTurn } from "./savedTurns";

interface RecordedTurn {
  run: StructuredRunDescriptor;
  events: StructuredRunEvent[];
  status: string;
}

interface TurnsConversationInput<T extends RecordedTurn> {
  conversationId: string;
  title: string;
  viewer: { id: string; name: string };
  agentId: string;
  turns: readonly T[];
  /** The run as the person sees it, when that isn't how it was sent. */
  runOf?(turn: T): StructuredRunDescriptor;
}

const built = new WeakMap<RecordedTurn, { key: string; result: StructuredTranscriptResult }>();

/** The messages and steps of a conversation's turns. A turn is built again only when it changed. */
export function turnsConversation<T extends RecordedTurn>({
  conversationId,
  title,
  viewer,
  agentId,
  turns,
  runOf = ({ run }) => run,
}: TurnsConversationInput<T>): {
  perTurn: { turn: T; result: StructuredTranscriptResult }[];
  conversation: GlobalAiConversation | undefined;
} {
  const perTurn = turns.map((turn) => {
    const key = [conversationId, viewer.id, viewer.name].join("\0");
    const known = built.get(turn);
    if (known?.key === key) return { turn, result: known.result };
    const result = buildStructuredTranscript({
      conversationId,
      viewerUserId: viewer.id,
      author: viewer,
      run: runOf(turn),
      events: turn.events,
    });
    built.set(turn, { key, result });
    return { turn, result };
  });
  return {
    perTurn,
    conversation: perTurn.length
      ? {
          id: conversationId,
          agentId,
          title,
          createdAt: perTurn[0]!.result.createdAt,
          updatedAt: perTurn.at(-1)!.result.updatedAt,
          messages: perTurn.flatMap(({ result }) => result.messages),
          remote: true,
        }
      : undefined,
  };
}

/** What was said in turns that ended well or were stopped, for an agent that continues from them. */
export const saidInTurns = (turns: readonly ConversationTurn[]) =>
  turns
    .filter(({ status }) => status === "completed" || status === "canceled")
    .map(({ run, events, status }) => {
      const { messages } = buildStructuredTranscript({
        conversationId: run.session_id,
        viewerUserId: run.owner_user_id,
        run,
        events,
      });
      return {
        prompt: run.prompt,
        reply:
          messages[1].content || (status === "canceled" ? "(Stopped before finishing)" : undefined),
        at: run.created_at ?? new Date().toISOString(),
      };
    });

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
