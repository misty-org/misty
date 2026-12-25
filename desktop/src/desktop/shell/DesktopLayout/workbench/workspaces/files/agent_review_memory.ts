// Keeps which files still wait for review across a reload or a restart. Only paths, runs, line
// numbers and checksums are kept here. The texts come from the file itself and from what was saved
// before the run on its own computer, and a review comes back only when both are exactly as before.
// An edit asked for in the editor has no run, so the lines it replaced are kept until it is decided
// about. Files that may hold secrets never go to a model, so they have none of those.
import { carryChange } from "@misty/work/project/three_way_merge";
import {
  getAgentReview,
  restoreAgentReview,
  useAgentReviewStore,
  type AgentRun,
} from "@misty/work/project/agent_review_store";
import { agentAccountId } from "@/features/agents/run_events";
import { hostOf } from "@misty/work/project/remote_folder";
import { pathInFolder } from "@misty/work/project/agent_edit_items";
import {
  copiedParts,
  joinedParts,
  linesOnlyIn,
  type CopiedPart,
} from "@misty/work/project/copied_parts";
import { runFileVersions } from "./run_file_versions";
import { draftAt, normalizedText, onAnyFileSaved } from "./workspace_drafts";
import { readFileText } from "./workspace_files";

interface KeptReview {
  runs: AgentRun[];
  /** Checksum of the file as it is, `null` when the agent deleted it. */
  text: string | null;
  /** Checksum of the file without the edits, `null` when the agent made it. */
  base: string | null;
  /** The file without the edits, from the file itself, from before each run and from `lines`. */
  parts: CopiedPart[];
  /** Lines an edit asked for in the editor replaced, which are nowhere else. */
  lines?: string;
  askedIn?: string;
  crlf?: boolean;
  at: number;
}
type Kept = Record<string, KeptReview>;

const SAVE_MS = 250;
const MOST_LINES = 200_000;
const MOST_KEPT = 500;
/** Snapshots of runs are kept this long. */
const KEPT_MS = 30 * 24 * 60 * 60 * 1000;

const keyOf = (account: string) => `misty.agent-reviews:${account}`;

function load(account: string): Kept {
  try {
    const kept: unknown = JSON.parse(localStorage.getItem(keyOf(account)) ?? "{}");
    return kept && typeof kept === "object" ? (kept as Kept) : {};
  } catch {
    return {};
  }
}

function change(account: string, path: string, review: KeptReview | undefined) {
  if (!account) return;
  const { [path]: before, ...others } = load(account);
  if (!before && !review) return;
  const kept = Object.entries(review ? { ...others, [path]: review } : others)
    .filter(([, { at }]) => Date.now() - at < KEPT_MS)
    .sort(([, a], [, b]) => b.at - a.at)
    .slice(0, MOST_KEPT);
  try {
    if (kept.length) localStorage.setItem(keyOf(account), JSON.stringify(Object.fromEntries(kept)));
    else localStorage.removeItem(keyOf(account));
  } catch {
    // Without room, the review lasts until the page is closed.
  }
}

async function checksum(text: string) {
  const digest = await crypto.subtle.digest("SHA-256", new TextEncoder().encode(text));
  return [...new Uint8Array(digest)].map((byte) => byte.toString(16).padStart(2, "0")).join("");
}

/** A file before a run: its text, `null` when it wasn't there, or nothing when that is unknown. */
async function beforeRun(run: AgentRun, path: string): Promise<string | null | undefined> {
  const folder = (await runFileVersions(run, []))?.folder;
  const relative = folder && pathInFolder(folder, path);
  if (!relative) return undefined;
  const file = (await runFileVersions(run, [relative]))?.files[0];
  if (file?.state === "text") return normalizedText(file.text ?? "");
  return file?.state === "absent" ? null : undefined;
}

/** What to keep of a review, or nothing when it couldn't be brought back from that. */
async function toKeep(path: string): Promise<KeptReview | undefined> {
  const review = getAgentReview(path);
  if (!review || (!review.runs?.length && !review.askedIn)) return undefined;
  const { runs = [], askedIn } = review;
  let { base, text } = review;
  const draft = draftAt(path);
  if (draft && text !== null) {
    // Typing that isn't saved goes away with the page, and leaves the file as it is on disk.
    const disk = normalizedText(draft.original);
    if (base !== null) base = carryChange(base, text, disk);
    text = disk;
  }
  if (base === text) return undefined;
  const before = await Promise.all(runs.map((run) => beforeRun(run, path)));
  if (base === null && !before.includes(null)) return undefined;
  const sources = [text ?? "", ...before.map((it) => it ?? "")];
  const lines = askedIn && base !== null ? linesOnlyIn(base, sources) : "";
  if (lines.length > MOST_LINES) return undefined;
  const parts = base === null ? [] : copiedParts(base, [...sources, lines]);
  if (!parts) return undefined;
  return {
    runs,
    ...(askedIn ? { askedIn } : {}),
    ...(lines ? { lines } : {}),
    text: text === null ? null : await checksum(text),
    base: base === null ? null : await checksum(base),
    parts,
    ...(review.crlf ? { crlf: true } : {}),
    at: Date.now(),
  };
}

/** Keeps the reviews in step with what the person and their agents do. */
export function keepReviews(account: () => string) {
  const timers = new Map<string, ReturnType<typeof setTimeout>>();
  const save = async (path: string, account: string) => {
    timers.delete(path);
    const review = getAgentReview(path);
    const kept = await toKeep(path).catch(() => undefined);
    // Another change since then is on its way here too.
    if (getAgentReview(path) === review && !timers.has(path)) change(account, path, kept);
  };
  const later = (path: string) => {
    clearTimeout(timers.get(path));
    const by = account();
    timers.set(
      path,
      setTimeout(() => void save(path, by), SAVE_MS),
    );
  };
  const stops = [
    useAgentReviewStore.subscribe(({ reviews }, { reviews: old }) => {
      for (const path of old.keys())
        if (!reviews.has(path)) {
          clearTimeout(timers.get(path));
          timers.delete(path);
          change(account(), path, undefined);
        }
      for (const [path, review] of reviews) if (old.get(path) !== review) later(path);
    }),
    onAnyFileSaved((path) => {
      if (getAgentReview(path)) later(path);
    }),
  ];
  return () => {
    stops.forEach((stop) => stop());
    timers.forEach((timer) => clearTimeout(timer));
  };
}

/**
 * The review as it was. `null` when the file or what was saved of it is different now, and nothing
 * when that can't be told at the moment.
 */
async function rebuilt(path: string, kept: KeptReview) {
  const folder = kept.askedIn ?? (await runFileVersions(kept.runs[0]!, []))?.folder;
  const relative = folder && pathInFolder(folder, path);
  if (!relative) return null;
  const now = await readFileText({ account: agentAccountId(), root: folder }, relative);
  if (!now) return undefined;
  if ((now.text === null ? null : await checksum(now.text)) !== kept.text) return null;
  const before = await Promise.all(kept.runs.map((run) => beforeRun(run, path)));
  const { runs, crlf, askedIn } = kept;
  if (kept.base === null)
    return before.includes(null) ? { path, base: null, text: now.text, crlf, runs, askedIn } : null;
  const sources = [now.text ?? "", ...before.map((it) => it ?? ""), kept.lines ?? ""];
  const base = joinedParts(kept.parts, sources);
  if (base === undefined || (await checksum(base)) !== kept.base) return null;
  return { path, base, text: now.text, crlf, runs, askedIn };
}

/**
 * Brings back the reviews of files on this computer, or of those in a folder on another one. What
 * can't be told right now stays for the next time, and what no longer fits is dropped.
 */
export async function recallReviews(account: string, root?: string): Promise<string[]> {
  const back: string[] = [];
  for (const [path, kept] of Object.entries(load(account))) {
    if (root ? !pathInFolder(root, path) : hostOf(path) !== "local") continue;
    if (getAgentReview(path)) continue;
    const review = await rebuilt(path, kept).catch(() => undefined);
    if (review === undefined || getAgentReview(path)) continue;
    if (load(account)[path]?.at !== kept.at) continue;
    if (review === null) change(account, path, undefined);
    else {
      restoreAgentReview(review);
      back.push(path);
    }
  }
  return back;
}
