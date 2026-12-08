import type { MistyState } from "./misty_state";
import type { GlobalAiConversation } from "./conversation_types";

export type MistySet = (
  partial: Partial<MistyState> | ((state: MistyState) => Partial<MistyState>),
) => void;
export type MistyGet = () => MistyState;

export function normalizeConversation(conversation: GlobalAiConversation): GlobalAiConversation {
  const now = new Date().toISOString();
  return {
    ...conversation,
    title: conversation.title?.trim() || "New conversation",
    createdAt: conversation.createdAt || now,
    updatedAt: conversation.updatedAt || now,
    modelId: conversation.modelId ?? "",
    messages: (conversation.messages ?? []).map((message) => ({
      ...message,
      state:
        message.state ??
        (message.role === "assistant" && !message.content ? "pending" : "completed"),
    })),
    remote: conversation.remote !== false,
  };
}
