// Adapted from desktop-cc-gui (MIT, Copyright (c) 2026 zhukunpenglinyutong).
import {
  stepArgs,
  stepTarget,
  toolParts,
  type ProgressTool,
} from "@/features/agents/progress/progress_timeline";
import type { GlobalAiMessage } from "@/features/agents/conversations/state/conversation_types";

const live = (message: GlobalAiMessage) =>
  message.state === "pending" || message.state === "streaming";

export function latestReply(messages: GlobalAiMessage[]): GlobalAiMessage | undefined {
  for (let index = messages.length - 1; index >= 0; index--)
    if (messages[index].role === "assistant") return messages[index];
  return undefined;
}

export function liveStep(reply: GlobalAiMessage | undefined): string | undefined {
  if (!reply || !live(reply)) return undefined;
  const running = [...(reply.progress ?? [])]
    .reverse()
    .find((item): item is ProgressTool => item.type === "tool" && item.state === "running");
  if (running)
    return `${toolParts(running.name, true, stepArgs(running)).verb} ${stepTarget(running)}`.trim();
  return reply.activity && !/^[a-z_]+$/.test(reply.activity) ? reply.activity : undefined;
}
