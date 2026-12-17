import type {
  GlobalAiConversation,
  GlobalAiMessage,
} from "@/features/agents/conversations/state/conversation_types";
import type { TurnView } from "@/features/agents/turns/turn_view";
import { turnPhrase } from "@/features/agents/progress/turn_model";
import { itemsToProgress } from "@/features/agents/turns/turn_items";

export function liveReply(message: GlobalAiMessage) {
  return (
    message.role === "assistant" && (message.state === "pending" || message.state === "streaming")
  );
}

export function replyOpened(message: GlobalAiMessage, engine: TurnView | undefined) {
  return Boolean(
    (!engine?.items.length &&
      message.progress?.some((item) => item.type !== "note" || item.text.trim())) ||
    message.citations?.length ||
    message.appRequest?.state === "pending" ||
    message.notebook ||
    message.subagents?.length ||
    message.folderGrants?.length ||
    engine?.questions.length ||
    engine?.approvals.length ||
    engine?.todos.length ||
    engine?.helpers.length ||
    engine?.plan ||
    engine?.retry ||
    engine?.compacting ||
    engine?.background,
  );
}

export function replyTalking(message: GlobalAiMessage, engine: TurnView | undefined) {
  return turnPhrase({
    progress: engine?.items.length ? itemsToProgress(engine.items) : message.progress,
    engine,
    writing: Boolean(message.content.trim()),
    waitingOnApp: message.appRequest?.state === "pending",
  }).talking;
}

export function latestLiveReply(conversation: GlobalAiConversation | undefined) {
  const messages = conversation?.messages ?? [];
  for (let index = messages.length - 1; index >= 0; index -= 1) {
    const message = messages[index];
    if (message && liveReply(message)) return message;
  }
  return undefined;
}
