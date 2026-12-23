import { createDeviceSetting } from "@/shared/lib/device_setting";
import type { Transfer } from "./transfers";
import { pathsIn, readAgain } from "./transfer_again";

/** A transfer as it is kept for the next time Misty opens. */
export type PastTransfer = Pick<
  Transfer,
  | "opId"
  | "jobId"
  | "label"
  | "from"
  | "to"
  | "items"
  | "queuedAt"
  | "startedAt"
  | "endedAt"
  | "state"
  | "doneBytes"
  | "totalBytes"
  | "error"
  | "noPause"
  | "again"
>;

const KEPT = 200;
const WEEK = 7 * 24 * 60 * 60 * 1000;
/** How many paths are kept for trying again, over all transfers. The oldest lose theirs first. */
const MOST_PATHS = 5000;

const isText = (value: unknown): value is string => typeof value === "string";
const isCount = (value: unknown): value is number => typeof value === "number" && value >= 0;
const text = (value: unknown) => (isText(value) ? value : undefined);
const count = (value: unknown) => (isCount(value) ? value : undefined);
const states = new Set(["queued", "running", "paused", "done", "failed", "cancelled"]);

export const isOver = ({ state }: Pick<Transfer, "state">) =>
  state === "done" || state === "failed" || state === "cancelled";

function readOne(stored: unknown): PastTransfer | null {
  if (!stored || typeof stored !== "object") return null;
  const one = stored as Record<string, unknown>;
  const { opId, label, queuedAt, state } = one;
  if (!isText(opId) || !isText(label) || !isCount(queuedAt) || !states.has(state as string))
    return null;
  return {
    opId,
    label,
    queuedAt,
    state: state as Transfer["state"],
    jobId: text(one.jobId),
    from: text(one.from),
    to: text(one.to),
    items: count(one.items),
    startedAt: count(one.startedAt),
    endedAt: count(one.endedAt),
    doneBytes: count(one.doneBytes) ?? 0,
    totalBytes: count(one.totalBytes) ?? 0,
    error: text(one.error),
    noPause: one.noPause === true || undefined,
    again: readAgain(one.again),
  };
}

/** The newest ones of the last week. */
function trimmed(list: PastTransfer[]): PastTransfer[] {
  const since = Date.now() - WEEK;
  let paths = 0;
  return list
    .filter((each) => (each.endedAt ?? each.queuedAt) >= since)
    .slice(0, KEPT)
    .map((each) => {
      if (!each.again) return each;
      paths += pathsIn(each.again);
      return paths > MOST_PATHS ? { ...each, again: undefined } : each;
    });
}

export function readHistory(stored: unknown): PastTransfer[] {
  return Array.isArray(stored) ? trimmed(stored.flatMap((each) => readOne(each) ?? [])) : [];
}

const useHistory = createDeviceSetting<PastTransfer[]>({
  scope: "files-transfers",
  defaults: [],
  normalize: readHistory,
});

const same = (a: PastTransfer, b: PastTransfer) =>
  a.opId === b.opId || (a.jobId !== undefined && a.jobId === b.jobId);

const LOCK = "misty:files-transfer:";
const working = new Map<string, () => void>();

/** Held while this window does the work, so another window doesn't take it for one that was lost. */
function markWorking(opId: string, on: boolean) {
  if (!on) {
    working.get(opId)?.();
    working.delete(opId);
    return;
  }
  if (working.has(opId) || typeof navigator === "undefined" || !navigator.locks) return;
  const over = new Promise<void>((resolve) => working.set(opId, resolve));
  void navigator.locks.request(LOCK + opId, () => over).catch(() => undefined);
}

/** The work that a window which is still open is doing. */
export async function workedOn(): Promise<Set<string>> {
  if (typeof navigator === "undefined" || !navigator.locks) return new Set(working.keys());
  const { held = [], pending = [] } = await navigator.locks.query();
  return new Set(
    [...held, ...pending].flatMap(({ name }) =>
      name?.startsWith(LOCK) ? [name.slice(LOCK.length)] : [],
    ),
  );
}

const waiting = new Map<string, PastTransfer>();

let writing = false;

function write() {
  writing = false;
  const changed = [...waiting.values()];
  waiting.clear();
  if (!changed.length) return;
  useHistory.getState().set((now) => {
    const rest = now.filter((each) => !changed.some((one) => same(one, each)));
    return trimmed([...changed, ...rest].sort((a, b) => b.queuedAt - a.queuedAt));
  });
}

/** Keeps how a transfer stands now. */
export function keepTransfer(transfer: Transfer) {
  const { opId, jobId, label, from, to, items, queuedAt, startedAt, endedAt } = transfer;
  const { state, doneBytes, totalBytes, error, noPause, again } = transfer;
  markWorking(opId, !isOver(transfer));
  if (!writing) queueMicrotask(write);
  writing = true;
  waiting.set(opId, {
    ...{ opId, jobId, label, from, to, items, queuedAt, startedAt, endedAt },
    ...{ state, doneBytes, totalBytes, error, noPause },
    again: state === "done" ? undefined : again,
  });
}

export function forgetFinished() {
  for (const [opId, each] of waiting) if (isOver(each)) waiting.delete(opId);
  useHistory.getState().set((now) => now.filter((each) => !isOver(each)));
}

export async function pastTransfers(): Promise<PastTransfer[]> {
  await useHistory.getState().load();
  return useHistory.getState().value;
}
