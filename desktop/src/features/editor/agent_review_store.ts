import { create } from "zustand";

export interface AgentEditReview {
  /** Shared workspace document key (`documentKey(owner, relative)`). */
  key: string;
  relative: string;
  /** File content before the agent wrote to disk. */
  before: string;
  /** File content after the agent wrote to disk. */
  after: string;
  updatedAt: number;
}

interface AgentReviewState {
  reviews: ReadonlyMap<string, AgentEditReview>;
}

export const useAgentReviewStore = create<AgentReviewState>(() => ({
  reviews: new Map(),
}));

/**
 * Records an agent's disk write so the open file displays in-place Keep/Undo hunks via
 * `@codemirror/merge`. Preserves the earliest unreviewed `before` baseline when an agent makes
 * multiple successive edits before the user reviews them.
 */
export function recordAgentEdit(key: string, relative: string, before: string, after: string) {
  if (before === after) return;
  const current = useAgentReviewStore.getState().reviews;
  const existing = current.get(key);
  const next = new Map(current);
  const originalBefore = existing?.before ?? before;
  if (originalBefore === after) {
    next.delete(key);
  } else {
    next.set(key, {
      key,
      relative,
      before: originalBefore,
      after,
      updatedAt: Date.now(),
    });
  }
  useAgentReviewStore.setState({ reviews: next });
}

export function clearAgentReview(key: string) {
  const current = useAgentReviewStore.getState().reviews;
  if (!current.has(key)) return;
  const next = new Map(current);
  next.delete(key);
  useAgentReviewStore.setState({ reviews: next });
}

export function getAgentReview(key: string): AgentEditReview | undefined {
  return useAgentReviewStore.getState().reviews.get(key);
}
