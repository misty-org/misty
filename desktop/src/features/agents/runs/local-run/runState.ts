import { withToolEvent } from "@features/agents/localRun";
import { settleProgress } from "@features/agents/localRun";
import { readRunFollow } from "@features/agents/runs/invocations/invocationSubscription";
import { itemList, itemsToProgress } from "@misty/agent-kit/turns/turnItems";
import { itemsOfEvents } from "@misty/agent-kit/turns/runItems";
import type {
  AgentSubagent,
  AiCitation,
  AiInvocationEvent,
  AiProgressItem,
} from "@misty/agent-kit/runs/invocationTypes";

interface RunProgress {
  items: AiProgressItem[];
  citations?: AiCitation[];
  subagents?: AgentSubagent[];
}

export function progressOf(events: AiInvocationEvent[]): RunProgress {
  let message: { content: string; progress?: AiProgressItem[] } = { content: "" };
  const citations: AiCitation[] = [];
  let subagents: AgentSubagent[] | undefined;
  for (const event of events) {
    if (
      event.type === "tool.started" ||
      event.type === "tool.completed" ||
      event.type === "tool.failed" ||
      event.type === "tool.detail"
    )
      message = withToolEvent(message, event);
    else if (event.type === "citation") citations.push(event.citation);
    else if (event.type === "delegation.updated") subagents = event.delegation.children;
  }
  const items = itemList(itemsOfEvents(events));
  return {
    items: settleProgress(items.length ? itemsToProgress(items) : message.progress) ?? [],
    ...(citations.length ? { citations } : {}),
    ...(subagents ? { subagents } : {}),
  };
}

export const localRunProgress = async (runId: string) =>
  progressOf((await readRunFollow(runId)).events);
