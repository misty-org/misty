// T3 keeps each comparison in its own thread. Misty retains the private
// output and Stop handles only in the original window, never in a channel.
import { createStore, useStore } from "zustand";
import { apiSessionInvalidEvent } from "@/api/client/session";
import { useUserStore } from "@/features/account/core";
import { onSpaceWindowSwitch, useProfileWindowStore } from "@/features/app-windows";
import { useChannelDevicesStore } from "./channel_hosting";
import type { Comparison, ComparisonConsent, ComparisonTarget, Checkout } from "./model_comparison";
import type { FileReviewState } from "./private_file_run";
import type { ThreadPlace } from "./thread_types";

export type ComparisonRow = { state?: FileReviewState; folder?: string };
export const comparisonActive = (state?: FileReviewState) =>
  state?.phase === "running" || state?.phase === "preparing";

export function createBatch() {
  const rows = createStore<Record<string, ComparisonRow>>(() => ({}));
  const stops = new Map<string, () => Promise<void>>();
  let disposed = false;
  return {
    rows,
    stops,
    update(target: ComparisonTarget, patch: ComparisonRow) {
      if (disposed) return;
      if (patch.state && !comparisonActive(patch.state)) stops.delete(target.thread);
      rows.setState((state) => ({ [target.thread]: { ...state[target.thread], ...patch } }));
    },
    dispose() {
      if (disposed) return;
      disposed = true;
      for (const stop of stops.values()) void stop();
      stops.clear();
      rows.setState({}, true);
    },
  };
}

type Batch = ReturnType<typeof createBatch>;
interface KeptComparison {
  review: Comparison;
  checkout: Checkout;
  consent?: ComparisonConsent;
  batch: Batch;
  release(): void;
}

const kept = createStore<ReadonlyMap<string, KeptComparison>>(() => new Map());

function key(account: string, place: ThreadPlace) {
  return JSON.stringify([
    account,
    place.spaceId,
    place.projectId,
    place.channelId,
    place.agentId,
    place.threadId,
  ]);
}

function valid(review: Comparison) {
  try {
    review.verifyOwner();
    return true;
  } catch {
    return false;
  }
}

export function useKeptComparison(account: string, place?: ThreadPlace) {
  const session = useStore(kept, (all) => (place ? all.get(key(account, place)) : undefined));
  return session && valid(session.review) ? session.review : undefined;
}

export function keptComparison(review: Comparison) {
  const session = kept.getState().get(key(review.input.accountId, review.input.place));
  return session?.review === review ? session : undefined;
}

/** Only an explicit Minimize keeps a batch alive when its composer unmounts. */
export function keepComparison(entry: Omit<KeptComparison, "release">) {
  const { review, batch } = entry;
  review.verifyOwner();
  const id = key(review.input.accountId, review.input.place);
  const existing = kept.getState().get(id);
  if (existing?.batch === batch) return;
  if (existing) throw new Error("A comparison is already open in this thread.");
  const release = () => {
    if (kept.getState().get(id)?.batch !== batch) return;
    leaveSpace();
    leaveProfile();
    leaveAccount();
    leaveDevice();
    window.removeEventListener(apiSessionInvalidEvent, release);
    window.removeEventListener("pagehide", release);
    const next = new Map(kept.getState());
    next.delete(id);
    kept.setState(next, true);
    batch.dispose();
  };
  const check = () => {
    if (!valid(review)) release();
  };
  const leaveSpace = onSpaceWindowSwitch(release);
  const leaveProfile = useProfileWindowStore.subscribe((next, prev) => {
    if (next.windowId !== prev.windowId || next.profile.id !== prev.profile.id) release();
  });
  const leaveAccount = useUserStore.subscribe(check);
  const leaveDevice = useChannelDevicesStore.subscribe(check);
  window.addEventListener(apiSessionInvalidEvent, release);
  window.addEventListener("pagehide", release);
  kept.setState(new Map(kept.getState()).set(id, { ...entry, release }), true);
}
