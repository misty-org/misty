// Adapted from T3 Code packages/client-runtime/src/work-log/presentation.ts
// (3230a8a3, MIT © 2026 T3 Tools Inc.). Filter presentation only.
import { usageLimitNotice } from "@/features/agents/progress/usage_limits";
import { createContext } from "react";
import type { ToolCallVisibility } from "@/features/settings/chat_options";
import type { TurnSegment } from "@/features/agents/turns/turn_items";
import type { AiProgressItem } from "@/features/agents/runs/invocations/invocation_types";
import type { GlobalAiMessage } from "@/features/agents/conversations/state/conversation_types";

export const ChatActivityVisibility = createContext<ToolCallVisibility>("showAll");

export function visibleActivity<T extends AiProgressItem>(
  items: T[],
  visibility: ToolCallVisibility,
): T[] {
  if (visibility === "showAll") return items;
  return items.filter((entry) => {
    if (entry.type === "note") return visibility !== "zen";
    if (entry.state === "failed" || entry.error || usageLimitNotice(entry.activity?.output))
      return true;
    return visibility === "hideSuccessful" && entry.state !== "completed";
  });
}

// Don't discard steering prompts, action cards, approval requests or failures.
// Zen only replaces intermediate text once the final reply has arrived.
export function visibleSegments(
  segments: TurnSegment[],
  visibility: ToolCallVisibility,
  completed: boolean,
) {
  if (visibility === "showAll") return segments;
  const final =
    visibility === "zen" && completed
      ? segments.findLast((segment) => segment.kind !== "steps")
      : undefined;
  return segments.flatMap((segment) => {
    if (segment.kind === "text" && final?.kind === "text" && segment !== final) return [];
    if (segment.kind !== "steps") return [segment];
    const steps = visibleActivity(segment.steps ?? [], visibility);
    return steps.length ? [{ ...segment, steps }] : [];
  });
}

export function lastOwnPrompt(messages: readonly GlobalAiMessage[] | undefined, enabled = true) {
  if (!enabled) return;
  return messages?.findLast(
    (message) => message.role === "user" && message.author?.mine && !message.source,
  )?.id;
}
