import { useEffect, useMemo } from "react";
import { create } from "zustand";
import { watchAllRunEvents } from "@/features/agents/runs/local-run/local_run_events";
import { readRunFollow } from "@/features/agents/runs/invocations/invocation_subscription";
import type { EngineOutput, Item } from "@misty/work/turns/turn_item_types";
import {
  applyOutput,
  emptyTurnItems,
  seedItems,
  type TurnItems,
} from "@misty/work/turns/turn_items";
import { engineOutputOf, itemsOfEvents } from "@misty/work/turns/run_items";
import { turnView, type TurnView } from "@misty/work/turns/turn_view";

/** A turn's items, whether they were rebuilt from saved events, and whether live engine deltas feed them. */
type StoredTurnItems = TurnItems & { rebuilt?: boolean; liveStream?: boolean };

interface TurnItemsStore {
  byRun: Record<string, StoredTurnItems>;
}

export const useTurnItemsStore = create<TurnItemsStore>(() => ({ byRun: {} }));

function change(runId: string, next: (current: StoredTurnItems) => StoredTurnItems) {
  if (!runId) return;
  useTurnItemsStore.setState((state) => {
    const current = state.byRun[runId] ?? emptyTurnItems();
    const changed = next(current);
    return changed === current ? state : { byRun: { ...state.byRun, [runId]: changed } };
  });
}

/** Two copies of one growing reply as one, or nothing when they don't meet. */
function joined(saved: string, reported: string): string | undefined {
  if (saved.includes(reported)) return saved;
  for (let shared = Math.min(saved.length, reported.length); shared > 0; shared -= 1) {
    if (saved.endsWith(reported.slice(0, shared))) return saved + reported.slice(shared);
  }
  return undefined;
}

/**
 * The saved conversation and the agent name the same reply differently. What the agent reports is
 * added to the saved copy, so the reply never shows twice while it is being written.
 */
function addToSavedReply(current: StoredTurnItems, output: EngineOutput) {
  if (!current.rebuilt || output.type !== "item_upserted") return undefined;
  const item = output.data;
  if (item.type !== "assistant_message" || item.parentId || item.id in current.items)
    return undefined;
  const alreadySaid = Object.values(current.items).some(
    (known) =>
      known.type === "assistant_message" && !known.parentId && known.text.includes(item.text),
  );
  if (alreadySaid) return current;
  const last = current.items[current.order[current.order.length - 1] ?? ""];
  if (last?.type !== "assistant_message" || last.parentId) return undefined;
  const text = joined(last.text, item.text);
  return text === undefined
    ? undefined
    : { ...current, items: { ...current.items, [last.id]: { ...last, text } } };
}

export function applyTurnOutput(runId: string, output: EngineOutput) {
  change(runId, (current) => {
    const next = addToSavedReply(current, output) ?? applyOutput(current, output);
    return next === current && current.liveStream ? current : { ...next, liveStream: true };
  });
}

export function seedTurnItems(runId: string, items: readonly Item[]) {
  if (!runId || !items.length) return;
  useTurnItemsStore.setState((state) => {
    const current = state.byRun[runId];
    if (current?.liveStream && current.ended) return state;
    return {
      byRun: { ...state.byRun, [runId]: { ...seedItems(items), ended: true } },
    };
  });
}

export function baseTurnItems(runId: string, items: readonly Item[]) {
  if (!runId) return;
  useTurnItemsStore.setState((state) => {
    if (state.byRun[runId]?.liveStream) return state;
    return {
      byRun: { ...state.byRun, [runId]: { ...seedItems(items), rebuilt: true } },
    };
  });
}

export function useTurnItems(runId: string | undefined): TurnItems | undefined {
  return useTurnItemsStore((state) => (runId ? state.byRun[runId] : undefined));
}

let watching = false;

export function watchTurnItems() {
  if (watching) return;
  watching = true;
  try {
    watchAllRunEvents((runId, event) => {
      const output = engineOutputOf(event);
      if (output) applyTurnOutput(runId, output);
    });
  } catch {
    watching = false;
  }
}

const restored = new Set<string>();

export async function restoreTurnItems(runId: string): Promise<TurnItems | undefined> {
  const known = useTurnItemsStore.getState().byRun[runId];
  if (known || restored.has(runId)) return known;
  restored.add(runId);
  const follow = await readRunFollow(runId).catch(() => undefined);
  const state = follow ? itemsOfEvents(follow.events) : undefined;
  if (!state) return undefined;
  useTurnItemsStore.setState((current) =>
    current.byRun[runId] ? current : { byRun: { ...current.byRun, [runId]: state } },
  );
  return useTurnItemsStore.getState().byRun[runId];
}

export function useTurnView(runId: string | undefined, live: boolean): TurnView | undefined {
  const state = useTurnItems(runId);
  useEffect(() => {
    if (!runId) return;
    watchTurnItems();
    if (!live) void restoreTurnItems(runId);
  }, [runId, live]);
  return useMemo(() => turnView(state), [state]);
}
