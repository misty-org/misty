import type { EngineTodo } from "../runs/invocationTypes";
import type { Item, ItemOf } from "./turnItemTypes";
import {
  helpersOf,
  itemList,
  reasoningOf,
  terminalStatus,
  todosOf,
  waitingApprovals,
  type TurnHelper,
  type TurnItems,
} from "./turnItems";

export interface TurnRetry {
  attempt: number;
  max?: number;
  message: string;
}

export interface TurnView {
  items: Item[];
  thinking: string;
  answering: boolean;
  questions: ItemOf<"input_request">[];
  plan?: ItemOf<"proposed_plan">;
  todos: EngineTodo[];
  todosNote?: string;
  compacting: boolean;
  retry?: TurnRetry;
  background: number;
  helpers: TurnHelper[];
  approvals: ItemOf<"approval_request">[];
  unresponsive?: ItemOf<"interrupt_request">;
  model?: string;
  effort?: string;
  ended: boolean;
}

const topLevel = (item: Item) => !item.parentId;

function retryOf(items: readonly Item[], ended: boolean): TurnRetry | undefined {
  if (ended) return undefined;
  const own = items.filter(topLevel);
  const last = own.findLast((item) => item.type === "error" && Boolean(item.retry));
  if (last?.type !== "error" || !last.retry) return undefined;
  // An agent that says when it went on again keeps the retry open until then.
  if (terminalStatus(last.status) && last !== own.at(-1)) return undefined;
  return {
    attempt: last.retry.attempt,
    max: last.retry.maxAttempts ?? undefined,
    message: last.failure.message,
  };
}

export function turnView(state: TurnItems | undefined): TurnView | undefined {
  if (!state || !state.order.length) return undefined;
  const items = itemList(state);
  const ended = Boolean(state.ended);
  const { todos, note } = todosOf(items);
  const plan = items
    .filter((item): item is ItemOf<"proposed_plan"> => item.type === "proposed_plan")
    .at(-1);
  const unresponsive = items
    .filter(
      (item): item is ItemOf<"interrupt_request"> =>
        item.type === "interrupt_request" && Boolean(item.unresponsiveAtMs),
    )
    .at(-1);
  return {
    items,
    thinking: reasoningOf(items),
    answering:
      ended ||
      items.some(
        (item) => item.type === "assistant_message" && topLevel(item) && Boolean(item.text.trim()),
      ),
    questions: items.filter(
      (item): item is ItemOf<"input_request"> => item.type === "input_request",
    ),
    plan,
    todos,
    todosNote: note,
    compacting:
      !ended && items.some((item) => item.type === "compaction" && !terminalStatus(item.status)),
    retry: retryOf(items, ended),
    background: ended ? 0 : (state.background ?? 0),
    helpers: helpersOf(items),
    approvals: waitingApprovals(items),
    unresponsive:
      ended || !unresponsive || terminalStatus(unresponsive.status) ? undefined : unresponsive,
    model: state.session?.model ?? undefined,
    effort: state.session?.effort ?? undefined,
    ended,
  };
}

export const questionWaiting = (item: ItemOf<"input_request">) =>
  !terminalStatus(item.status) && item.answers == null;

export const planWaiting = (plan: ItemOf<"proposed_plan"> | undefined) =>
  Boolean(plan && !plan.streaming && plan.review.state === "waiting");
