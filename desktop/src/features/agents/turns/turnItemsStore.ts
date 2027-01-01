import { useEffect, useMemo } from "react";
import { create } from "zustand";
import { watchAllRunEvents } from "@features/agents/runs/local-run/localRunEvents";
import { readRunFollow } from "@features/agents/runs/invocations/invocationSubscription";
import type { EngineOutput, Item } from "@misty/agent-kit/turns/turnItemTypes";
import {
  applyOutput,
  emptyTurnItems,
  seedItems,
  terminalStatus,
  type TurnItems,
} from "@misty/agent-kit/turns/turnItems";
import { engineOutputOf, itemsOfEvents } from "@misty/agent-kit/turns/runItems";
import { turnView, type TurnView } from "@misty/agent-kit/turns/turnView";

/** A turn's items, whether they were rebuilt from saved events, and whether live engine deltas feed them. */
type StoredTurnItems = TurnItems & {
  rebuilt?: boolean;
  liveStream?: boolean;
  sourceItems?: readonly Item[];
};

interface TurnItemsStore {
  byRun: Record<string, StoredTurnItems>;
  interactiveKey: string;
}

function isRunInteractive(state: TurnItems | undefined): boolean {
  if (!state) return false;
  for (const id of state.order) {
    const item = state.items[id];
    if (!item) continue;
    if (
      (item.type === "approval_request" && !terminalStatus(item.status)) ||
      (item.type === "input_request" && item.answers == null && !terminalStatus(item.status)) ||
      (item.type === "proposed_plan" &&
        (item.streaming || item.review.state === "waiting" || item.review.state === "draft"))
    ) {
      return true;
    }
  }
  return false;
}

function computeInteractiveKey(byRun: Record<string, StoredTurnItems>): string {
  const active: string[] = [];
  for (const [runId, state] of Object.entries(byRun)) {
    if (isRunInteractive(state)) active.push(runId);
  }
  return active.join("\0");
}

function updateRunEntry(
  state: TurnItemsStore,
  runId: string,
  nextEntry: StoredTurnItems,
): TurnItemsStore {
  const prevEntry = state.byRun[runId];
  if (prevEntry === nextEntry) return state;
  const byRun = { ...state.byRun, [runId]: nextEntry };
  const wasInteractive = isRunInteractive(prevEntry);
  const nowInteractive = isRunInteractive(nextEntry);
  const interactiveKey =
    wasInteractive === nowInteractive ? state.interactiveKey : computeInteractiveKey(byRun);
  return { byRun, interactiveKey };
}

export const useTurnItemsStore = create<TurnItemsStore>(() => ({ byRun: {}, interactiveKey: "" }));

function change(runId: string, next: (current: StoredTurnItems) => StoredTurnItems) {
  if (!runId) return;
  useTurnItemsStore.setState((state) => {
    const current = state.byRun[runId] ?? emptyTurnItems();
    const changed = next(current);
    return changed === current ? state : updateRunEntry(state, runId, changed);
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
    if (current?.ended && current.sourceItems === items) return state;
    return updateRunEntry(state, runId, {
      ...seedItems(items),
      ended: true,
      sourceItems: items,
    });
  });
}

export function baseTurnItems(runId: string, items: readonly Item[]) {
  if (!runId) return;
  useTurnItemsStore.setState((state) => {
    const current = state.byRun[runId];
    if (current?.liveStream) return state;
    if (!current?.ended && current?.rebuilt && current.sourceItems === items) return state;
    return updateRunEntry(state, runId, {
      ...seedItems(items),
      rebuilt: true,
      sourceItems: items,
    });
  });
}

export function useTurnItems(runId: string | undefined): TurnItems | undefined {
  return useTurnItemsStore((state) => (runId ? state.byRun[runId] : undefined));
}

let watching = false;
type BufferedDelta = Extract<EngineOutput, { type: "item_delta" }>;
const pendingDeltas = new Map<string, BufferedDelta[]>();
let deltaFrame = 0;

function flushPendingDeltas(onlyRunId?: string) {
  if (onlyRunId !== undefined) {
    const queued = pendingDeltas.get(onlyRunId);
    if (!queued?.length) return;
    pendingDeltas.delete(onlyRunId);
    change(onlyRunId, (current) => {
      let next = current;
      for (const delta of queued) next = applyOutput(next, delta);
      return next === current && current.liveStream ? current : { ...next, liveStream: true };
    });
    return;
  }
  deltaFrame = 0;
  if (pendingDeltas.size === 0) return;
  const entries = [...pendingDeltas.entries()];
  pendingDeltas.clear();
  useTurnItemsStore.setState((state) => {
    let nextState = state;
    for (const [runId, queued] of entries) {
      const current = nextState.byRun[runId] ?? emptyTurnItems();
      let next = current;
      for (const delta of queued) next = applyOutput(next, delta);
      if (next !== current || !current.liveStream) {
        nextState = updateRunEntry(nextState, runId, { ...next, liveStream: true });
      }
    }
    return nextState;
  });
}

export function watchTurnItems() {
  if (watching) return;
  watching = true;
  try {
    watchAllRunEvents((runId, event) => {
      const output = engineOutputOf(event);
      if (!output) return;
      if (output.type === "item_delta" && typeof requestAnimationFrame === "function") {
        let list = pendingDeltas.get(runId);
        if (!list) {
          list = [];
          pendingDeltas.set(runId, list);
        }
        const prev = list[list.length - 1];
        if (
          prev &&
          prev.data.itemId === output.data.itemId &&
          prev.data.field === output.data.field
        ) {
          prev.data = { ...prev.data, chunk: prev.data.chunk + output.data.chunk };
        } else {
          list.push({ type: "item_delta", data: { ...output.data } });
        }
        if (!deltaFrame) deltaFrame = requestAnimationFrame(() => flushPendingDeltas());
        return;
      }
      flushPendingDeltas(runId);
      applyTurnOutput(runId, output);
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
    current.byRun[runId] ? current : updateRunEntry(current, runId, state),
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
