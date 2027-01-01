import { create } from "zustand";
import { carryChange, countChanges } from "@misty/core/project/threeWayMerge";

/** A run of an agent, and the project it was seen in when that is on another computer. */
export interface AgentRun {
  runId: string;
  /** The project's address, such as `device:<id>:/path`. */
  root?: string;
}

/** One file with edits by the person's own agent that nobody has looked at yet. */
export interface AgentReview {
  /** Absolute, so every view of the file shares the review. */
  path: string;
  /** The file without those edits. `null` when the agent made the file. */
  base: string | null;
  /** The file with them, as last seen. `null` when the agent deleted it. */
  text: string | null;
  /** How many places are different. */
  changes: number;
  /** The file had Windows line endings, for bringing back a deleted one. */
  crlf?: boolean;
  /** The runs that made the edits. An edit asked for in the editor has none. */
  runs?: AgentRun[];
  /** The project folder, when a model changed the file from the editor. No run has a copy then. */
  askedIn?: string;
}

export const useAgentReviewStore = create<{ reviews: ReadonlyMap<string, AgentReview> }>(() => ({
  reviews: new Map(),
}));

export const getAgentReview = (path: string) => useAgentReviewStore.getState().reviews.get(path);

function put(path: string, review: AgentReview | undefined) {
  const { reviews } = useAgentReviewStore.getState();
  const existing = reviews.get(path);
  const keep = review && review.base !== review.text ? review : undefined;
  if (!keep && !existing) return;
  if (
    keep &&
    existing &&
    keep.base === existing.base &&
    keep.text === existing.text &&
    keep.changes === existing.changes &&
    keep.crlf === existing.crlf &&
    keep.askedIn === existing.askedIn &&
    (keep.runs?.length ?? 0) === (existing.runs?.length ?? 0)
  ) {
    return;
  }
  const next = new Map(reviews);
  if (keep) next.set(path, keep);
  else next.delete(path);
  useAgentReviewStore.setState({ reviews: next });
}

function measured(review: Omit<AgentReview, "changes">): AgentReview {
  const { base, text } = review;
  return { ...review, changes: base === null || text === null ? 1 : countChanges(base, text) };
}

/** An agent changed the file from `before` to `after`. Earlier edits stay up for review. */
export function agentChanged(
  path: string,
  before: string | null,
  after: string | null,
  { crlf, run, askedIn }: { crlf?: boolean; run?: AgentRun; askedIn?: string } = {},
) {
  const review = getAgentReview(path);
  const runs = [...(review?.runs ?? [])];
  if (run && !runs.some((it) => it.runId === run.runId)) runs.push(run);
  if (!review) return put(path, measured({ path, base: before, text: after, crlf, runs, askedIn }));
  // Somebody may have typed on since: the review then already holds the newer text.
  const text = review.text === before ? after : review.text;
  put(
    path,
    measured({
      ...review,
      text,
      crlf: review.crlf ?? crlf,
      runs,
      askedIn: review.askedIn ?? askedIn,
    }),
  );
}

/** Puts back a review from before the page was reloaded. */
export function restoreAgentReview(review: Omit<AgentReview, "changes">) {
  if (!getAgentReview(review.path)) put(review.path, measured(review));
}

/**
 * Something else changed the file: the person, git, a formatter, another app. That is nothing to
 * review, so it goes into the version without the agent's edits as well.
 */
export function otherChanged(path: string, before: string | null, after: string | null) {
  const review = getAgentReview(path);
  if (!review || before === after) return;
  // Whoever deleted the file, or brought it back, has decided about it.
  if (before === null || after === null) return put(path, undefined);
  put(
    path,
    measured({
      ...review,
      base: review.base === null ? null : carryChange(review.base, before, after),
      text: review.text === before ? after : review.text,
    }),
  );
}

/** Takes in whatever happened to a file since it was last seen. */
export function fileSeen(path: string, text: string | null) {
  const review = getAgentReview(path);
  if (review && review.text !== text) otherChanged(path, review.text, text);
}

/** The person kept, undid or typed something in the editor, which tells the two versions apart. */
export function reviewEdited(path: string, base: string, text: string, changes: number) {
  const review = getAgentReview(path);
  if (!review || review.text === null) return;
  if (review.base === null) return put(path, { ...review, text });
  put(path, changes > 0 ? { ...review, base, text, changes } : undefined);
}

let tellOthers: ((path: string) => void) | undefined;

/** Another window of this app hears about each file that was decided about. */
export function shareDecisions(tell: (path: string) => void) {
  tellOthers = tell;
}

/** Another window decided about the whole file. */
export const reviewDecidedElsewhere = (path: string) => put(path, undefined);

/** The person decided about the whole file. Their other windows forget about it too. */
export function finishAgentReview(path: string) {
  put(path, undefined);
  tellOthers?.(path);
}
