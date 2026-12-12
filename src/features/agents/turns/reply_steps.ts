import type { AiInvocationEvent } from "@/features/agents/runs/invocations/invocation_types";
import { stepArgs, toolParts } from "@/features/agents/progress/progress_timeline";
import type { Item } from "./turn_item_types";
import { itemList, itemsToProgress } from "./turn_items";
import { itemsOfEvents } from "./turn_items_store";

const fileName = (path: string) => path.split(/[\\/]/).filter(Boolean).pop() ?? path;

export function stepsOfItems(items: readonly Item[]): string[] {
  return itemsToProgress(items).flatMap((step) => {
    if (step.type !== "tool") return [];
    const { verb, subject } = toolParts(step.name, false, stepArgs(step));
    const target = step.path ? fileName(step.path) : subject;
    const said = [verb, target].filter(Boolean).join(" ");
    return [step.state === "failed" ? `${said} (failed)` : said];
  });
}

export function replyStepsOf(events: readonly AiInvocationEvent[]): {
  steps: string[];
  model: string;
} {
  const state = itemsOfEvents(events);
  return {
    steps: stepsOfItems(itemList(state)),
    model: state?.session?.model ?? "",
  };
}
