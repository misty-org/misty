import type {
  GlobalAiConversation,
  GlobalAiMessage,
} from "@/features/agents/conversations/state/conversation_types";
import { localChats } from "@/features/agents/conversations/state/local_chats";
import { newLocalConversation } from "@/features/agents/conversations/state/local_conversation";
import { useMistyStore } from "@/features/agents/conversations/state/use_misty_store";
import { homeSpaceOf } from "@/features/agents/personal/agent_home_space";
import { cursorAgent } from "./cursor_agent";

export const tutorKeepMs = 24 * 60 * 60 * 1000;

const kept = (message: GlobalAiMessage, now: number) =>
  now - Date.parse(message.createdAt) < tutorKeepMs;

export function tutorConversationOf(
  conversations: GlobalAiConversation[],
  agentId: string | undefined = cursorAgent()?.id,
): GlobalAiConversation | undefined {
  let found: GlobalAiConversation | undefined;
  for (const conversation of conversations)
    if (
      conversation.place === "tutor" &&
      (conversation.agentId || undefined) === agentId &&
      !conversation.archivedAt &&
      (!found || conversation.updatedAt > found.updatedAt)
    )
      found = conversation;
  return found;
}

export function keptTutorTurns(conversation: GlobalAiConversation): GlobalAiConversation {
  const now = Date.now();
  const messages = conversation.messages.filter((message) => kept(message, now));
  return messages.length === conversation.messages.length
    ? conversation
    : { ...conversation, messages };
}

function stale(conversation: GlobalAiConversation) {
  const now = Date.now();
  return (
    now - Date.parse(conversation.updatedAt) >= tutorKeepMs &&
    !conversation.messages.some((message) => kept(message, now))
  );
}

export async function tutorConversation(): Promise<string> {
  const state = useMistyStore.getState();
  const current = tutorConversationOf(state.conversations);
  if (current && !stale(current)) return current.id;
  if (current) {
    await localChats.deleteConversation(state.accountId, current.id).catch(() => undefined);
    useMistyStore.setState((now) => ({
      conversations: now.conversations.filter((c) => c.id !== current.id),
    }));
  }
  if (useMistyStore.getState().accountId !== state.accountId)
    throw new Error("Voice session canceled.");
  const made = tutorConversationOf(useMistyStore.getState().conversations);
  if (made && !stale(made)) return made.id;
  const agent = cursorAgent();
  const day = new Intl.DateTimeFormat(undefined, { month: "short", day: "numeric" }).format(
    new Date(),
  );
  const conversation = newLocalConversation(
    agent ? `On screen, ${day}` : "Cursor",
    agent ? homeSpaceOf(state.accountId, agent) || undefined : undefined,
    agent?.id,
    "tutor",
  );
  useMistyStore.setState((current) => ({
    conversations: [conversation, ...current.conversations.filter((c) => c.id !== conversation.id)],
  }));
  return conversation.id;
}
