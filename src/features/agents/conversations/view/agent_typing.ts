import type {
  GlobalAiConversation,
  GlobalAiMessage,
} from "@/features/agents/conversations/state/conversation_types";
import type { EngineTurn } from "./engine/engine_turn_store";
import { turnPhrase } from "@/features/agents/progress/turn_model";

export function liveReply(message: GlobalAiMessage) {
  return (
    message.role === "assistant" && (message.state === "pending" || message.state === "streaming")
  );
}

export function replyOpened(message: GlobalAiMessage, engine: EngineTurn | undefined) {
  return Boolean(
    message.progress?.length ||
    message.appRequest ||
    message.screenRequest ||
    message.notebook ||
    message.subagents?.length ||
    message.folderGrants?.length ||
    engine?.asks.length ||
    engine?.todos.length ||
    engine?.helpers.length ||
    engine?.plan ||
    engine?.retry ||
    engine?.compacting ||
    engine?.background,
  );
}

export function replyTalking(message: GlobalAiMessage, engine: EngineTurn | undefined) {
  return turnPhrase({
    progress: message.progress,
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
