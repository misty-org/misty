import { settleProgress } from "@/features/agents/progress/progress_timeline";
import { readRunState } from "@/features/agents/runs/invocations/invocation_subscription";
import type { GlobalAiConversation } from "./conversation_types";
import { isStoredChat, localChats } from "./local_chats";

const open = (message: GlobalAiConversation["messages"][number]) =>
  message.role === "assistant" && (message.state === "pending" || message.state === "streaming");

async function settleOrphanedReplies(
  conversation: GlobalAiConversation,
  running: string | undefined,
): Promise<GlobalAiConversation> {
  const replies = conversation.messages.filter(open);
  if (!replies.length) return conversation;
  const orphaned = new Set<string>();
  await Promise.all(
    replies.map(async (message) => {
      if (message.invocationId && message.invocationId === running) return;
      const state = message.invocationId
        ? await readRunState(message.invocationId).catch(() => "unknown")
        : "missing";
      if (state === "missing") orphaned.add(message.id);
    }),
  );
  if (!orphaned.size) return conversation;
  const next = {
    ...conversation,
    messages: conversation.messages.map((message) =>
      orphaned.has(message.id)
        ? {
            ...message,
            state: "failed" as const,
            retryable: true,
            content: message.content || "This run stopped before it finished.",
            progress: settleProgress(message.progress),
          }
        : message,
    ),
  };
  return next;
}

export async function syncLocalChats(
  accountId: string,
  local: GlobalAiConversation[],
  runningInvocation: () => string | undefined = () => undefined,
): Promise<GlobalAiConversation[]> {
  const settled = await Promise.all(
    local.map(async (conversation) => {
      const next = await settleOrphanedReplies(conversation, runningInvocation());
      if (next !== conversation) {
        const changed = next.messages.filter(
          (message) =>
            !conversation.messages.some((before) => before.id === message.id && before === message),
        );
        const deleted = conversation.messages
          .filter((before) => !next.messages.some((message) => message.id === before.id))
          .map((message) => message.id);
        await localChats.saveConversation(accountId, next, changed, deleted).catch(() => undefined);
      }
      return next;
    }),
  );
  return settled.sort((a, b) => Date.parse(b.updatedAt) - Date.parse(a.updatedAt));
}

export function persistLocalChats(
  subscribe: (
    listener: (
      state: { accountId: string; conversations: GlobalAiConversation[] },
      previous: { accountId: string; conversations: GlobalAiConversation[] },
    ) => void,
  ) => () => void,
): () => void {
  if (!localChats.available()) return () => undefined;
  const timers = new Map<string, ReturnType<typeof setTimeout>>();
  const latest = new Map<string, { accountId: string; conversation: GlobalAiConversation }>();
  const writes = new Map<string, Promise<void>>();
  return subscribe((state, previous) => {
    if (!state.accountId || state.conversations === previous.conversations) return;
    if (state.accountId !== previous.accountId) return;
    const before = new Map(previous.conversations.map((c) => [c.id, c]));
    for (const conversation of state.conversations) {
      if (before.get(conversation.id) === conversation || isStoredChat(conversation)) continue;
      latest.set(conversation.id, { accountId: state.accountId, conversation });
      clearTimeout(timers.get(conversation.id));
      timers.set(
        conversation.id,
        setTimeout(() => {
          timers.delete(conversation.id);
          const entry = latest.get(conversation.id);
          latest.delete(conversation.id);
          if (entry) {
            const previous = writes.get(conversation.id) ?? Promise.resolve();
            const write = previous
              .catch(() => undefined)
              .then(() => localChats.saveChangedConversation(entry.accountId, entry.conversation));
            writes.set(conversation.id, write);
            void write
              .catch(() => undefined)
              .finally(() => {
                if (writes.get(conversation.id) === write) writes.delete(conversation.id);
              });
          }
        }, 400),
      );
    }
  });
}
