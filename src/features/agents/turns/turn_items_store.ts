import { useEffect, useMemo } from "react";
import { create } from "zustand";
import { watchAllRunEvents } from "@/features/agents/runs/local-run/local_run_events";
import { readRunFollow } from "@/features/agents/runs/invocations/invocation_subscription";
import type { AiInvocationEvent } from "@/features/agents/runs/invocations/invocation_types";
import type { EngineOutput, Item, ItemDelta } from "./turn_item_types";
import {
  applyBatch,
  applyOutput,
  emptyTurnItems,
  itemList,
  seedItems,
  type TurnItems,
} from "./turn_items";
import { turnView, type TurnView } from "./turn_view";

interface TurnItemsStore {
  byRun: Record<string, TurnItems>;
}

export const useTurnItemsStore = create<TurnItemsStore>(() => ({ byRun: {} }));

function change(runId: string, next: (current: TurnItems) => TurnItems) {
  if (!runId) return;
  useTurnItemsStore.setState((state) => {
    const current = state.byRun[runId] ?? emptyTurnItems();
    const changed = next(current);
    return changed === current ? state : { byRun: { ...state.byRun, [runId]: changed } };
  });
}

export function applyTurnOutput(runId: string, output: EngineOutput) {
  change(runId, (current) => applyOutput(current, output));
}

export function applyTurnBatch(
  runId: string,
  upserts: readonly Item[],
  deltas: readonly ItemDelta[],
) {
  if (!upserts.length && !deltas.length) return;
  change(runId, (current) => applyBatch(current, upserts, deltas));
}

export function seedTurnItems(runId: string, items: readonly Item[]) {
  if (!runId || !items.length) return;
  useTurnItemsStore.setState((state) => ({
    byRun: { ...state.byRun, [runId]: { ...seedItems(items), ended: true } },
  }));
}

export function baseTurnItems(runId: string, items: readonly Item[]) {
  if (!runId) return;
  useTurnItemsStore.setState((state) => ({
    byRun: { ...state.byRun, [runId]: seedItems(items) },
  }));
}

export function turnItemsOf(runId: string | undefined): Item[] {
  return runId ? itemList(useTurnItemsStore.getState().byRun[runId]) : [];
}

export function useTurnItems(runId: string | undefined): TurnItems | undefined {
  return useTurnItemsStore((state) => (runId ? state.byRun[runId] : undefined));
}

export function engineOutputOf(event: AiInvocationEvent): EngineOutput | undefined {
  if (event.type !== "engine.items") return undefined;
  return event.output;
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

export function itemsOfEvents(events: readonly AiInvocationEvent[]): TurnItems | undefined {
  let state: TurnItems | undefined;
  for (const event of events) {
    const output = engineOutputOf(event);
    if (output) state = applyOutput(state ?? emptyTurnItems(), output);
    else if (state && event.type.startsWith("invocation.") && event.type !== "invocation.started")
      state = { ...state, ended: true };
  }
  return state;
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
