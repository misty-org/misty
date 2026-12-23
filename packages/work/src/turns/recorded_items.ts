import type { Item, ItemType } from "./turn_item_types";
import { isStep, terminalStatus } from "./turn_items";
import { planWaiting, questionWaiting } from "./turn_view";

/** The event that holds a whole item. A later one with the same item replaces it. */
export const itemEvent = "item";

/** The event that holds what a turn used so far. A later one replaces it. */
export const usageEvent = "usage";

const recorded = new Set<ItemType>([
  "proposed_plan",
  "todo_list",
  "input_request",
  "checkpoint",
  "compaction",
  "notice",
  "error",
  "html_render",
  "citation",
  "handoff",
]);

/** Whether a turn keeps this item whole. Replies, thinking and approvals have events of their own. */
export const recordsItem = (item: Item) =>
  recorded.has(item.type) ||
  isStep(item) ||
  (item.type === "user_message" &&
    (item.intent === "steer" || item.intent === "promoted_queued_to_steer"));

/** The item an event holds, or null when it is not one this version knows. */
export function readRecordedItem(payload: Record<string, unknown>): Item | null {
  const item = payload.item as Partial<Item> | null | undefined;
  if (!item || typeof item !== "object") return null;
  if (typeof item.id !== "string" || typeof item.type !== "string") return null;
  return recordsItem(item as Item) ? (item as Item) : null;
}

/** The steps these events hold whole, by the IDs Misty and the agent know them by. */
export function recordedSteps(
  events: readonly { kind: string; payload: Record<string, unknown> }[],
): Set<string> {
  const steps = new Set<string>();
  for (const event of events) {
    const item = event.kind === itemEvent ? readRecordedItem(event.payload) : null;
    if (item) for (const id of [item.id, item.native?.id]) if (id) steps.add(id);
  }
  return steps;
}

/** Whether an item now waits for the person, or stopped waiting. Other items say nothing about it. */
export function itemWaits(item: Item): boolean | undefined {
  if (item.type === "input_request") return questionWaiting(item);
  if (item.type === "proposed_plan") return planWaiting(item);
  return undefined;
}

/** What was still open when its turn ended never finished. */
export const closedItems = (items: readonly Item[]): Item[] =>
  items.map((item) => (terminalStatus(item.status) ? item : { ...item, status: "interrupted" }));
