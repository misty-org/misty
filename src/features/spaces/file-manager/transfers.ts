// Adapted from Kura (MIT, Copyright (c) 2026 Kura contributors). See NOTICE.
import { create } from "zustand";
import { disk, fileEvents, onFilesEvent, type JobStatus, type Progress } from "@/features/files";

export interface TransferWhere {
  from?: string;
  to?: string;
  items?: number;
  stoppable?: boolean;
  queuedNatively?: boolean;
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

const stateOf = (status: JobStatus): Transfer["state"] =>
  status === "completed" ? "done" : status;

function follow(next: Progress) {
  const store = useTransfers.getState();
  const known = store.byId[next.opId];
  if (!known) {
    if (!next.jobId || !next.status) return;
    store.add({
      opId: next.opId,
      jobId: next.jobId,
      label: next.label,
      queuedAt: Date.now(),
      state: stateOf(next.status),
      doneBytes: next.doneBytes,
      totalBytes: next.totalBytes,
      item: next.item,
      error: next.error,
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
  store.update(next.opId, change);
}

function restore() {
  void disk.jobs().then(
    (rows) => {
      const store = useTransfers.getState();
      for (const row of [...rows].reverse()) {
        if (row.kind !== "files.transfer" || store.byId[row.id]) continue;
        if (Object.values(store.byId).some((each) => each.jobId === row.id)) continue;
        store.add({
          opId: row.id,
          jobId: row.id,
          label: row.label,
          queuedAt: row.createdAt,
          endedAt: row.finishedAt ?? undefined,
          state: stateOf(row.status),
          doneBytes: row.progress?.done ?? 0,
          totalBytes: row.progress?.total ?? 0,
          item: row.progress?.item,
          error: row.error ?? undefined,
        });
      }
    },
    () => undefined,
  );
}

function listen() {
  if (listening) return;
  listening = true;
  onFilesEvent<Progress>(fileEvents.progress, follow);
  restore();
}

export function watchTransfers() {
  listen();
}

export const canStop = (transfer: Transfer) =>
  transfer.state === "queued" ||
  transfer.state === "paused" ||
  (transfer.state === "running" && transfer.stoppable !== false);

export const canPause = (transfer: Transfer) =>
  Boolean(transfer.jobId) && (transfer.state === "running" || transfer.state === "queued");

export const canResume = (transfer: Transfer) =>
  Boolean(transfer.jobId) && transfer.state === "paused";

const unfinished = (transfer: Transfer | undefined) =>
  transfer?.state === "running" || transfer?.state === "queued" || transfer?.state === "paused";

export const useTransfers = create<TransfersStore>((set) => ({
  byId: {},
  order: [],
  paused: false,
  add: (transfer) => {
    listen();
    set((now) => {
      const order = [transfer.opId, ...now.order.filter((id) => id !== transfer.opId)];
      const kept = order.slice(0, KEPT);
      const byId: Record<string, Transfer> = { [transfer.opId]: transfer };
      for (const id of kept) if (id !== transfer.opId && now.byId[id]) byId[id] = now.byId[id];
      return { order: kept, byId };
    });
  },
  update: (opId, change) =>
    set((now) => {
      const was = now.byId[opId];
      if (!was) return now;
      return { byId: { ...now.byId, [opId]: { ...was, ...change } } };
    }),
  clearFinished: () => {
    void disk.clearFinishedJobs().catch(() => undefined);
    set((now) => {
      const order = now.order.filter((id) => unfinished(now.byId[id]));
      return { order, byId: Object.fromEntries(order.map((id) => [id, now.byId[id]])) };
    });
  },
  setPaused: (paused) => {
    set({ paused });
    if (!paused) pump();
  },
}));

let running: string | null = null;
const waiting: { opId: string; start(): void; stop(reason: Error): void }[] = [];

function pump() {
  if (running || useTransfers.getState().paused) return;
  const next = waiting.shift();
  if (!next) return;
  running = next.opId;
  useTransfers.getState().update(next.opId, { state: "running", startedAt: Date.now() });
  next.start();
}

export function waitTurn(opId: string): Promise<void> {
  return new Promise((start, stop) => {
    waiting.push({ opId, start, stop });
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
  if (jobId) void disk.resumeJob(jobId).catch(() => undefined);
}
