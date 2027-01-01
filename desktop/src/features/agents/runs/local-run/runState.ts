import { settleProgress, withToolEvent } from "@features/agents/localRun";
import { readRunFollow } from "@features/agents/runs/invocations/invocationSubscription";
import { itemList, itemsToProgress } from "@misty/agent-kit/turns/turnItems";
import { itemsOfEvents } from "@misty/agent-kit/turns/runItems";
import type { AiInvocationEvent, AiProgressItem } from "@misty/agent-kit/runs/invocationTypes";

export function progressOf(events: AiInvocationEvent[]): AiProgressItem[] {
  const items = itemList(itemsOfEvents(events));
  if (items.length) return settleProgress(itemsToProgress(items)) ?? [];
  let message: { content: string; progress?: AiProgressItem[] } = { content: "" };
  for (const event of events)
    if (
      event.type === "tool.started" ||
      event.type === "tool.completed" ||
      event.type === "tool.failed" ||
      event.type === "tool.detail"
    )
      message = withToolEvent(message, event);
  return settleProgress(message.progress) ?? [];
}

export const localRunProgress = async (runId: string) =>
  progressOf((await readRunFollow(runId)).events);
