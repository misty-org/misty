// Adapted from Kura (MIT, Copyright (c) 2026 Kura contributors). See NOTICE.
import { create } from "zustand";
import {
  disk,
  fileEvents,
  onFilesEvent,
  type JobRow,
  type JobStatus,
  type Progress,
  type TransferResult,
} from "@/features/files";
import { forgetFinished, isOver, keepTransfer, pastTransfers, workedOn } from "./transfer_history";
import type { Again } from "./transfer_again";

export interface TransferWhere {
  from?: string;
  to?: string;
  items?: number;
  stoppable?: boolean;
  /** Its turn is the computer's own queue's to give, so it doesn't wait for one here. */
  queuedNatively?: boolean;
  /** The person was just asked, so it runs now, even while the queue is paused. */
  atOnce?: boolean;
  /** Running it again would need asking again, so the list doesn't offer to. */
  noRetry?: boolean;
  /** Another device takes part, and it doesn't wait for a pause here. */
  noPause?: boolean;
  /** What it takes to do this again after Misty was closed. */
  again?: Again;
}

export interface Transfer extends TransferWhere {
  opId: string;
  jobId?: string;
  label: string;
  queuedAt: number;
  startedAt?: number;
  endedAt?: number;
  state: "queued" | "running" | "paused" | "done" | "failed" | "cancelled";
  doneBytes: number;
  totalBytes: number;
  item?: string;
  error?: string;
  cancelling?: boolean;
  retry?: () => void;
}

interface TransfersStore {
  byId: Record<string, Transfer>;
  order: string[];
  paused: boolean;
  add(transfer: Transfer): void;
  update(opId: string, change: Partial<Transfer>): void;
  clearFinished(): void;
  setPaused(paused: boolean): void;
}

const KEPT = 200;

let listening = false;

/** The jobs Pause queue paused. Resume queue leaves alone the ones the person paused one by one. */
const pausedWithQueue = new Set<string>();
/** Resumed before their job had stopped, so they go on as soon as it says it paused. */
const resumeOnPause = new Set<string>();

/** Copies the computer's own queue runs, which are listed again after the page reloads. */
const REMOTE_KINDS = ["files.send", "files.receive", "files.between"];
const RESTORED_KINDS = ["files.transfer", "sources.transfer", "files.export", ...REMOTE_KINDS];

const stillMoving = (state: Transfer["state"]) => state === "running" || state === "queued";

const resumeJob = (jobId: string) => void disk.resumeJob(jobId).catch(() => undefined);

function pauseWithQueue(jobId: string) {
  pausedWithQueue.add(jobId);
  resumeOnPause.delete(jobId);
  void disk.pauseJob(jobId).catch(() => pausedWithQueue.delete(jobId));
}

/** Work that is kept for the next time Misty opens: what this window did, and what it did before. */
const kept = new Set<string>();

const stateOf = (status: JobStatus): Transfer["state"] =>
  status === "completed" ? "done" : status;

function follow(next: Progress) {
  const store = useTransfers.getState();
  const known =
    store.byId[next.opId] ??
    (next.jobId ? Object.values(store.byId).find((each) => each.jobId === next.jobId) : undefined);
  if (!known) {
    if (!next.jobId || !next.status) return;
    insert({
      opId: next.opId,
      jobId: next.jobId,
      label: next.label,
      queuedAt: Date.now(),
      state: stateOf(next.status),
      doneBytes: next.doneBytes,
      totalBytes: next.totalBytes,
      item: next.item,
      error: next.error,
      noPause: next.canPause === false,
    });
    return;
  }
  const change: Partial<Transfer> = {
    jobId: next.jobId ?? known.jobId,
    doneBytes: next.doneBytes,
    totalBytes: next.totalBytes,
    item: next.item,
  };
  if (next.status === "paused" || next.status === "running" || next.status === "queued") {
    if (known.state !== "done" && known.state !== "failed" && known.state !== "cancelled")
      change.state = next.status;
  } else if (next.status && !known.retry) {
    change.state = stateOf(next.status);
    change.endedAt = Date.now();
    change.error = next.error;
  }
  store.update(known.opId, change);
  // It began before Pause queue was pressed, but its job wasn't known yet.
  const now = useTransfers.getState().byId[known.opId];
  if (store.paused && !known.jobId && now?.jobId && canPause(now)) pauseWithQueue(now.jobId);
  if (now?.jobId && now.state === "paused" && resumeOnPause.delete(now.jobId)) resumeJob(now.jobId);
}

function insert(transfer: Transfer) {
  useTransfers.setState((now) => {
    const order = [transfer.opId, ...now.order.filter((id) => id !== transfer.opId)];
    const listed = order.slice(0, KEPT);
    const byId: Record<string, Transfer> = { [transfer.opId]: transfer };
    for (const id of listed) if (id !== transfer.opId && now.byId[id]) byId[id] = now.byId[id];
    return { order: listed, byId };
  });
}

/** How a job of the computer's own queue stands. One that left something out counts as failed. */
function fromRow(row: JobRow): Transfer {
  const left = (row.output as Partial<TransferResult> | null | undefined)?.failed?.[0];
  return {
    opId: row.id,
    jobId: row.id,
    label: row.label,
    queuedAt: row.createdAt,
    endedAt: row.finishedAt ?? undefined,
    state: row.status === "completed" && left ? "failed" : stateOf(row.status),
    doneBytes: row.progress?.done ?? 0,
    totalBytes: row.progress?.total ?? 0,
    item: row.progress?.item,
    error: row.error ?? left?.error,
    noPause: REMOTE_KINDS.includes(row.kind),
  };
}

/** Lists what this window doesn't know: the queue's own jobs, and what was done here before. */
async function restore() {
  const [rows, past, busy] = await Promise.all([
    disk.jobs().catch(() => null),
    pastTransfers(),
    workedOn(),
  ]);
  const { byId } = useTransfers.getState();
  const jobs = new Set(Object.values(byId).flatMap((each) => each.jobId ?? []));
  const left = new Map(
    (rows ?? [])
      .filter((row) => RESTORED_KINDS.includes(row.kind) && !byId[row.id] && !jobs.has(row.id))
      .map((row) => [row.id, row]),
  );
  const found: Transfer[] = [];
  const lost: Transfer[] = [];
  for (const one of past) {
    if (byId[one.opId] || (one.jobId && jobs.has(one.jobId))) continue;
    const row = one.jobId ? left.get(one.jobId) : undefined;
    if (row) left.delete(row.id);
    if (isOver(one)) found.push(one);
    else if (row) {
      const { label, from, to, items, queuedAt, startedAt, again } = one;
      found.push({ ...fromRow(row), label, from, to, items, queuedAt, startedAt, again });
    } else if (rows && !busy.has(one.opId))
      lost.push({
        ...one,
        state: "failed",
        endedAt: Date.now(),
        error: "Misty closed before this finished.",
      });
  }
  const again = [...found, ...lost];
  const all = [...[...left.values()].map(fromRow), ...again];
  if (!all.length) return;
  for (const each of again) kept.add(each.opId);
  useTransfers.setState((now) => {
    const listed = [...now.order.map((id) => now.byId[id]), ...all]
      .sort((a, b) => b.queuedAt - a.queuedAt)
      .slice(0, KEPT);
    return {
      order: listed.map((each) => each.opId),
      byId: Object.fromEntries(listed.map((each) => [each.opId, each])),
    };
  });
  lost.forEach(keepTransfer);
}

function listen() {
  if (listening) return;
  listening = true;
  onFilesEvent<Progress>(fileEvents.progress, follow);
  void restore();
}

export function watchTransfers() {
  listen();
}

export const canStop = (transfer: Transfer) =>
  transfer.state === "queued" ||
  transfer.state === "paused" ||
  (transfer.state === "running" && transfer.stoppable !== false);

export const canPause = (transfer: Transfer) =>
  Boolean(transfer.jobId) && !transfer.noPause && stillMoving(transfer.state);

export const canResume = (transfer: Transfer) =>
  Boolean(transfer.jobId) && transfer.state === "paused";

const unfinished = (transfer: Transfer | undefined) => transfer !== undefined && !isOver(transfer);

export const useTransfers = create<TransfersStore>((set, get) => ({
  byId: {},
  order: [],
  paused: false,
  add: (transfer) => {
    listen();
    kept.add(transfer.opId);
    insert(transfer);
    keepTransfer(transfer);
  },
  update: (opId, change) => {
    const was = get().byId[opId];
    if (!was) return;
    const next = { ...was, ...change };
    set((now) => ({ byId: { ...now.byId, [opId]: next } }));
    if (
      kept.has(opId) &&
      (["state", "jobId", "error"] as const).some((key) => was[key] !== next[key])
    )
      keepTransfer(next);
  },
  clearFinished: () => {
    void disk.clearFinishedJobs().catch(() => undefined);
    forgetFinished();
    set((now) => {
      const order = now.order.filter((id) => unfinished(now.byId[id]));
      return { order, byId: Object.fromEntries(order.map((id) => [id, now.byId[id]])) };
    });
  },
  setPaused: (paused) => {
    if (get().paused === paused) return;
    set({ paused });
    if (paused) {
      for (const each of Object.values(get().byId))
        if (each.jobId && canPause(each)) pauseWithQueue(each.jobId);
      return;
    }
    for (const each of Object.values(get().byId)) {
      if (!each.jobId || !pausedWithQueue.has(each.jobId)) continue;
      if (each.state === "paused") resumeJob(each.jobId);
      else if (stillMoving(each.state)) resumeOnPause.add(each.jobId);
    }
    pausedWithQueue.clear();
    pump();
  },
}));

let running: string | null = null;
interface Waiting {
  opId: string;
  native: boolean;
  start(): void;
  stop(reason: Error): void;
}
let waiting: Waiting[] = [];

function begin(next: Waiting) {
  useTransfers.getState().update(next.opId, { state: "running", startedAt: Date.now() });
  next.start();
}

function pump() {
  if (useTransfers.getState().paused) return;
  const native = waiting.filter((each) => each.native);
  waiting = waiting.filter((each) => !each.native);
  native.forEach(begin);
  if (running) return;
  const next = waiting.shift();
  if (!next) return;
  running = next.opId;
  begin(next);
}

/** Resolves once the operation may run. `native` ones wait only while the queue is paused. */
export function waitTurn(opId: string, native = false): Promise<void> {
  return new Promise((start, stop) => {
    waiting.push({ opId, native, start, stop });
    pump();
  });
}

export function endTurn(opId: string) {
  if (running === opId) running = null;
  pump();
}

export function cancelTransfer(opId: string) {
  const transfer = useTransfers.getState().byId[opId];
  useTransfers.getState().update(opId, { cancelling: true });
  const index = waiting.findIndex((each) => each.opId === opId);
  if (index >= 0) {
    const [left] = waiting.splice(index, 1);
    left.stop(new Error("Cancelled"));
    return;
  }
  if (transfer?.jobId === opId) {
    void disk.cancelJob(opId).catch(() => undefined);
    return;
  }
  void disk.cancel(opId).catch(() => undefined);
}

export function pauseTransfer(opId: string) {
  const jobId = useTransfers.getState().byId[opId]?.jobId;
  if (jobId) void disk.pauseJob(jobId).catch(() => undefined);
}

export function resumeTransfer(opId: string) {
  const jobId = useTransfers.getState().byId[opId]?.jobId;
  if (!jobId) return;
  pausedWithQueue.delete(jobId);
  resumeJob(jobId);
}
