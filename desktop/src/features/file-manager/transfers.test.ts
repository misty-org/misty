import { act, renderHook, waitFor } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { answer, emit, flush, refuse, resetNative, sent } from "./tests/native";

vi.mock("@/shared/platform/native_invoke", async () => ({
  invoke: (await import("./tests/native")).invoke,
}));
vi.mock("@tauri-apps/api/webview", async () => (await import("./tests/native")).webview);
vi.mock("@/shared/platform/tauri", () => ({
  hasTauriInternals: () => true,
  safeTauriAssetUrl: (path: string) => path,
}));
const notices = vi.hoisted(() => ({ notify: vi.fn() }));
vi.mock("@misty/ui", async (original) => ({ ...(await original<object>()), ...notices }));

import {
  canPause,
  canResume,
  canStop,
  cancelTransfer,
  endTurn,
  pauseTransfer,
  resumeTransfer,
  useTransfers,
  waitTurn,
  watchTransfers,
  type Transfer,
} from "./transfers";
import { cancelOperation, runOperation, stepUndo, useUndo } from "./use_operations";

const hooks = () => ({ started: vi.fn(), ended: vi.fn() });
const transfer = (opId: string, more: Partial<Transfer> = {}): Transfer => ({
  opId,
  label: "Copying",
  queuedAt: 1,
  state: "running",
  doneBytes: 0,
  totalBytes: 0,
  ...more,
});
const byId = (opId: string) => useTransfers.getState().byId[opId];

beforeEach(() => {
  localStorage.clear();
  resetNative();
  notices.notify.mockClear();
  useTransfers.setState({ byId: {}, order: [], paused: false });
});

describe("what a transfer allows", () => {
  it("stops, pauses and resumes only in the right states", () => {
    expect(canStop(transfer("a", { state: "queued" }))).toBe(true);
    expect(canStop(transfer("a", { state: "running", stoppable: false }))).toBe(false);
    expect(canStop(transfer("a", { state: "done" }))).toBe(false);
    expect(canPause(transfer("a", { jobId: "j" }))).toBe(true);
    expect(canPause(transfer("a"))).toBe(false);
    expect(canPause(transfer("a", { jobId: "j", noPause: true }))).toBe(false);
    expect(canResume(transfer("a", { jobId: "j", state: "paused" }))).toBe(true);
    expect(canResume(transfer("a", { jobId: "j" }))).toBe(false);
  });
});

describe("the transfers list", () => {
  it("puts new transfers first, updates them and clears the finished", async () => {
    answer("jobs_list", []);
    const store = useTransfers.getState();
    store.add(transfer("a", { state: "done" }));
    store.add(transfer("b"));
    store.add(transfer("a", { state: "done" }));
    expect(useTransfers.getState().order).toEqual(["a", "b"]);
    store.update("b", { doneBytes: 5 });
    store.update("missing", { doneBytes: 5 });
    expect(byId("b").doneBytes).toBe(5);
    useTransfers.getState().clearFinished();
    expect(useTransfers.getState().order).toEqual(["b"]);
    await flush();
    expect(sent("jobs_clear_finished")).toHaveLength(1);
  });

  it("keeps the latest two hundred", () => {
    for (let index = 0; index < 205; index += 1) useTransfers.getState().add(transfer(`t${index}`));
    expect(useTransfers.getState().order).toHaveLength(200);
    expect(byId("t0")).toBeUndefined();
    expect(byId("t204")).toBeDefined();
  });

  it("follows native progress, adding jobs it didn't start", async () => {
    watchTransfers();
    await flush();
    emit("files://progress", { opId: "x", label: "Nope", doneBytes: 0, totalBytes: 0 });
    expect(byId("x")).toBeUndefined();
    emit("files://progress", {
      opId: "j1",
      jobId: "j1",
      label: "Copying",
      status: "running",
      doneBytes: 1,
      totalBytes: 10,
    });
    expect(byId("j1")).toMatchObject({ state: "running", doneBytes: 1 });
    emit("files://progress", {
      opId: "j1",
      label: "Copying",
      status: "paused",
      doneBytes: 2,
      totalBytes: 10,
      item: "a.txt",
    });
    expect(byId("j1")).toMatchObject({ state: "paused", doneBytes: 2, item: "a.txt", jobId: "j1" });
    emit("files://progress", {
      opId: "j1",
      label: "Copying",
      status: "failed",
      error: "disk full",
      doneBytes: 2,
      totalBytes: 10,
    });
    expect(byId("j1")).toMatchObject({ state: "failed", error: "disk full" });
    emit("files://progress", {
      opId: "j1",
      label: "Copying",
      status: "running",
      doneBytes: 3,
      totalBytes: 10,
    });
    expect(byId("j1").state).toBe("failed");
    emit("files://progress", {
      opId: "j2",
      jobId: "j2",
      label: "Moving",
      status: "completed",
      doneBytes: 1,
      totalBytes: 1,
    });
    expect(byId("j2").state).toBe("done");
  });

  it("shows a copy to another device, and leaves it going when the queue is paused", async () => {
    watchTransfers();
    emit("files://progress", {
      opId: "send-1",
      jobId: "send-1",
      label: "Sending “a.txt” to another device",
      status: "running",
      canPause: false,
      doneBytes: 1,
      totalBytes: 5,
    });
    const sending = useTransfers.getState().byId["send-1"];
    expect(sending).toMatchObject({ state: "running", noPause: true });
    expect([canPause(sending), canStop(sending)]).toEqual([false, true]);
    useTransfers.getState().setPaused(true);
    useTransfers.getState().setPaused(false);
    expect(sent("jobs_pause")).toEqual([]);
    cancelTransfer("send-1");
    expect(sent("jobs_cancel")).toHaveLength(1);
  });

  it("restores the native queue's transfers it hasn't seen", async () => {
    vi.resetModules();
    answer("jobs_list", [
      {
        id: "r1",
        kind: "files.transfer",
        label: "Copying",
        status: "completed",
        priority: "normal",
        progress: { done: 5, total: 5, unit: "bytes", item: "z" },
        error: null,
        createdAt: 1,
        updatedAt: 2,
        finishedAt: 3,
      },
      {
        id: "r2",
        kind: "index",
        label: "Indexing",
        status: "running",
        priority: "low",
        progress: null,
        error: null,
        createdAt: 1,
        updatedAt: 2,
        finishedAt: null,
      },
      {
        id: "r3",
        kind: "files.transfer",
        label: "Moving",
        status: "failed",
        priority: "normal",
        progress: null,
        error: "gone",
        createdAt: 1,
        updatedAt: 2,
        finishedAt: null,
      },
      {
        id: "r4",
        kind: "files.receive",
        label: "Receiving",
        status: "running",
        priority: "normal",
        progress: null,
        error: null,
        createdAt: 1,
        updatedAt: 2,
        finishedAt: null,
      },
      {
        id: "r5",
        kind: "files.between",
        label: "Copying",
        status: "running",
        priority: "normal",
        progress: null,
        error: null,
        createdAt: 1,
        updatedAt: 2,
        finishedAt: null,
      },
    ]);
    const fresh = await import("./transfers");
    fresh.watchTransfers();
    await waitFor(() =>
      expect(fresh.useTransfers.getState().order).toEqual(["r1", "r3", "r4", "r5"]),
    );
    expect(fresh.useTransfers.getState().byId.r4).toMatchObject({ noPause: true });
    expect(fresh.useTransfers.getState().byId.r5).toMatchObject({ noPause: true });
    expect(fresh.useTransfers.getState().byId.r1).toMatchObject({
      state: "done",
      doneBytes: 5,
      item: "z",
      endedAt: 3,
    });
    expect(fresh.useTransfers.getState().byId.r3).toMatchObject({ state: "failed", error: "gone" });
  });
});

describe("turns and stopping", () => {
  it("runs one queued transfer at a time and holds the queue while paused", async () => {
    useTransfers.getState().add(transfer("one", { state: "queued" }));
    useTransfers.getState().add(transfer("two", { state: "queued" }));
    const first = waitTurn("one");
    await first;
    expect(byId("one").state).toBe("running");
    let secondStarted = false;
    const second = waitTurn("two").then(() => (secondStarted = true));
    await flush();
    expect(secondStarted).toBe(false);
    useTransfers.getState().setPaused(true);
    endTurn("one");
    await flush();
    expect(secondStarted).toBe(false);
    useTransfers.getState().setPaused(false);
    await second;
    expect(byId("two").state).toBe("running");
    endTurn("two");
  });

  it("cancels a waiting transfer, a native job and a running copy", async () => {
    useTransfers.getState().add(transfer("busy"));
    useTransfers.getState().add(transfer("waiting", { state: "queued" }));
    await waitTurn("busy");
    const waiting = waitTurn("waiting");
    cancelTransfer("waiting");
    await expect(waiting).rejects.toThrow("Cancelled");
    expect(byId("waiting").cancelling).toBe(true);
    endTurn("busy");

    useTransfers.getState().add(transfer("job", { jobId: "job" }));
    cancelTransfer("job");
    cancelOperation("plain");
    pauseTransfer("job");
    resumeTransfer("job");
    pauseTransfer("unknown");
    await flush();
    expect(sent("jobs_cancel")).toEqual([{ id: "job" }]);
    expect(sent("files_cancel")).toEqual([{ opId: "plain" }]);
    expect(sent("jobs_pause")).toEqual([{ id: "job" }]);
    expect(sent("jobs_resume")).toEqual([{ id: "job" }]);
  });
});

describe("pausing the queue", () => {
  it("pauses the native jobs under way and resumes only those", async () => {
    useTransfers.getState().add(transfer("moving", { jobId: "moving" }));
    useTransfers.getState().add(transfer("held", { jobId: "held", state: "paused" }));
    useTransfers.getState().add(transfer("over", { jobId: "over", state: "done" }));
    useTransfers.getState().setPaused(true);
    await flush();
    expect(sent("jobs_pause")).toEqual([{ id: "moving" }]);
    useTransfers.getState().update("moving", { state: "paused" });
    useTransfers.getState().setPaused(false);
    await flush();
    expect(sent("jobs_resume")).toEqual([{ id: "moving" }]);
  });

  it("holds new copies until it resumes, then starts them together", async () => {
    useTransfers.getState().setPaused(true);
    const work = vi.fn(async () => ({ created: [], failed: [], cancelled: false }));
    const seen = hooks();
    const both = [1, 2].map(() => runOperation("Copying", work, { queuedNatively: true }, seen));
    await flush();
    expect(work).not.toHaveBeenCalled();
    expect(byId(seen.started.mock.calls[0]?.[0] ?? useTransfers.getState().order[0]).state).toBe(
      "queued",
    );
    useTransfers.getState().setPaused(false);
    await Promise.all(both);
    expect(work).toHaveBeenCalledTimes(2);
  });

  it("deletes at once even while the queue is paused, and never offers to again", async () => {
    useTransfers.getState().setPaused(true);
    const seen = hooks();
    await runOperation(
      "Deleting",
      async () => ({ failed: [], cancelled: true }),
      { atOnce: true, noRetry: true },
      seen,
    );
    const deleting = byId(seen.started.mock.calls[0][0] as string);
    expect(deleting.state).toBe("cancelled");
    expect(deleting.retry).toBeUndefined();
    const partly = hooks();
    await runOperation(
      "Deleting",
      async () => ({ failed: [{ path: "/a", error: "busy" }], cancelled: false }),
      { atOnce: true, noRetry: true },
      partly,
    );
    expect(byId(partly.started.mock.calls[0][0] as string)).toMatchObject({
      state: "failed",
      error: "busy",
    });
  });
});

describe("runOperation", () => {
  it("records a finished operation and its first failure", async () => {
    const seen = hooks();
    const result = await runOperation(
      "Copying",
      async () => ({
        created: ["/b/a"],
        failed: [{ path: "/a", error: "locked" }],
        cancelled: false,
      }),
      { from: "/a", to: "/b", items: 1, queuedNatively: true },
      seen,
    );
    expect(result.created).toEqual(["/b/a"]);
    const opId = seen.started.mock.calls[0][0] as string;
    expect(seen.ended).toHaveBeenCalledWith(opId);
    expect(byId(opId)).toMatchObject({ state: "failed", error: "locked", from: "/a", to: "/b" });
    expect(byId(opId).retry).toBeTypeOf("function");
  });

  it("waits its turn and records done or cancelled", async () => {
    const seen = hooks();
    await runOperation("Zipping", async () => "/a.zip", undefined, seen);
    expect(byId(seen.started.mock.calls[0][0] as string).state).toBe("done");
    const later = hooks();
    await runOperation(
      "Moving",
      async () => ({ created: [], failed: [], cancelled: true }),
      undefined,
      later,
    );
    expect(byId(later.started.mock.calls[0][0] as string).state).toBe("cancelled");
  });

  it("records a failure, or a stop the person asked for, and passes the error on", async () => {
    const seen = hooks();
    await expect(
      runOperation("Copying", async () => Promise.reject(new Error("no room")), undefined, seen),
    ).rejects.toThrow("no room");
    expect(byId(seen.started.mock.calls[0][0] as string)).toMatchObject({
      state: "failed",
      error: "no room",
    });
    const stopped = hooks();
    await expect(
      runOperation(
        "Copying",
        async (opId) => {
          useTransfers.getState().update(opId, { cancelling: true });
          throw new Error("Cancelled");
        },
        { queuedNatively: true },
        stopped,
      ),
    ).rejects.toThrow();
    expect(byId(stopped.started.mock.calls[0][0] as string)).toMatchObject({
      state: "cancelled",
      error: undefined,
    });
  });

  it("runs again from its retry", async () => {
    const work = vi.fn(async () => "ok");
    const seen = hooks();
    await runOperation("Copying", work, { queuedNatively: true }, seen);
    byId(seen.started.mock.calls[0][0] as string).retry?.();
    await waitFor(() => expect(work).toHaveBeenCalledTimes(2));
  });
});

describe("undo", () => {
  it("reads the undo state and steps it", async () => {
    answer("op:files.undo_state", { undo: "Move" });
    answer("op:files.undo", { redo: "Move" });
    const { result } = renderHook(() => useUndo());
    await waitFor(() => expect(result.current).toEqual({ undo: "Move" }));
    await act(() => stepUndo("undo"));
    expect(result.current).toEqual({ redo: "Move" });
  });

  it("says when a step fails", async () => {
    refuse("op:files.redo", "Nothing to redo");
    await stepUndo("redo");
    expect(notices.notify).toHaveBeenCalledWith({ message: "Nothing to redo", tone: "error" });
  });
});
