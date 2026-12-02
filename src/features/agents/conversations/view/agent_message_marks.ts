import { useMistyStore } from "@/features/agents/conversations/state/use_misty_store";
import type { GlobalAiMessage } from "@/features/agents/conversations/state/conversation_types";

function patchMessage(
  conversationId: string,
  messageId: string,
  patch: (message: GlobalAiMessage) => GlobalAiMessage | null,
) {
  useMistyStore.setState((state) => ({
    conversations: state.conversations.map((conversation) =>
      conversation.id === conversationId
        ? {
            ...conversation,
            messages: conversation.messages.flatMap((item) => {
              if (item.id !== messageId) return [item];
              const next = patch(item);
              return next ? [next] : [];
            }),
          }
        : conversation,
    ),
  }));
}

export function toggleMessageReaction(conversationId: string, messageId: string, emoji: string) {
  patchMessage(conversationId, messageId, (message) => {
    const given = message.reactions ?? [];
    return {
      ...message,
      reactions: given.includes(emoji) ? given.filter((item) => item !== emoji) : [...given, emoji],
    };
  });
}

export function toggleMessagePin(conversationId: string, messageId: string) {
  patchMessage(conversationId, messageId, (message) => ({
    ...message,
    pinnedAt: message.pinnedAt ? undefined : new Date().toISOString(),
  }));
}

export function deleteMessage(conversationId: string, messageId: string) {
  patchMessage(conversationId, messageId, () => null);
}
