import { act, cleanup, renderHook } from "@testing-library/react";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { apiSessionInvalidEvent } from "@/api/client/session";
import { deferred } from "@/tests/deferred";
import { useAutomationRuns } from "./use_automation_runs";
import type { ScheduleAttempt } from "./hub_automation";

const service = vi.hoisted(() => ({ runs: vi.fn(), valid: true }));
vi.mock("./hub_automation", () => ({ hubAutomation: { scheduleRuns: service.runs } }));
vi.mock("./linked_thread", () => ({
  linkedOwner: () => ({ account: "owner", spaceId: "space" }),
  currentLinkedOwner: () => service.valid,
}));

const task = {
  id: "a",
  space_id: "space",
  channel_id: "channel",
  created_by: "owner",
  config_version: "a".repeat(64),
  name: "Review",
  message: "Read",
  schedule: "@daily",
  enabled: true,
};
const run: ScheduleAttempt = {
  id: "attempt",
  thread_id: "thread",
  channel_id: "channel",
  status: "queued",
  automatic: true,
  attempted_at: "2026-12-01T01:00:00Z",
};
const settled = { ...run, status: "replied" as const };
const calls = () => service.runs.mock.calls.map(([, id]) => id);
beforeEach(() => {
  vi.useFakeTimers();
  service.runs.mockReset();
  service.valid = true;
  vi.spyOn(document, "visibilityState", "get").mockReturnValue("visible");
});
afterEach(() => {
  cleanup();
  vi.useRealTimers();
  vi.restoreAllMocks();
});

it("follows a queued lease on focus and running lease on interval without polling completed schedules", async () => {
  service.runs
    .mockResolvedValueOnce({ runs: [run] })
    .mockResolvedValueOnce({ runs: [settled] })
    .mockResolvedValueOnce({ runs: [{ ...run, status: "running" }] })
    .mockResolvedValueOnce({ runs: [settled] });
  const { result } = renderHook(() => useAutomationRuns([task, { ...task, id: "b" }], 0));
  await act(async () => {
    await vi.advanceTimersByTimeAsync(0);
  });
  expect(calls()).toEqual(["a", "b"]);
  await act(async () => {
    window.dispatchEvent(new Event("focus"));
  });
  expect(result.current?.entries.map((row) => row.run.status)).toEqual(["running", "replied"]);
  await act(async () => {
    await vi.advanceTimersByTimeAsync(90_000);
  });
  expect(result.current?.entries.map((row) => row.run.status)).toEqual(["replied", "replied"]);
  expect(calls()).toEqual(["a", "b", "a", "a"]);
});

it("skips hidden and invalid scopes, coalesces refreshes and drops revoked rows", async () => {
  const request = deferred<{ runs: ScheduleAttempt[] }>();
  service.runs.mockResolvedValueOnce({ runs: [run] }).mockImplementationOnce(() => request.promise);
  const { result } = renderHook(() => useAutomationRuns([task], 0));
  await act(async () => {
    await vi.advanceTimersByTimeAsync(0);
  });
  service.valid = false;
  await act(async () => {
    window.dispatchEvent(new Event("focus"));
  });
  service.valid = true;
  const visibility = vi.spyOn(document, "visibilityState", "get").mockReturnValue("hidden");
  await act(async () => {
    await vi.advanceTimersByTimeAsync(30_000);
  });
  expect(calls()).toEqual(["a"]);
  visibility.mockReturnValue("visible");
  await act(async () => {
    document.dispatchEvent(new Event("visibilitychange"));
    window.dispatchEvent(new Event("focus"));
    await vi.advanceTimersByTimeAsync(30_000);
  });
  expect(calls()).toEqual(["a", "a"]);
  await act(async () => request.reject(new Error("revoked")));
  expect(result.current?.entries).toEqual([]);
  expect(result.current?.failures).toEqual([task]);
});

it("drops a pending refresh after the reviewed version changes", async () => {
  const request = deferred<{ runs: ScheduleAttempt[] }>();
  service.runs
    .mockResolvedValueOnce({ runs: [run] })
    .mockImplementationOnce(() => request.promise)
    .mockResolvedValueOnce({ runs: [settled] });
  const { result, rerender } = renderHook(
    (revision: number) => useAutomationRuns([task], revision),
    { initialProps: 0 },
  );
  await act(async () => {
    await vi.advanceTimersByTimeAsync(0);
    window.dispatchEvent(new Event("focus"));
  });
  const signal = service.runs.mock.calls[1]![4] as AbortSignal;
  rerender(1);
  expect(signal.aborted).toBe(true);
  await act(async () => request.resolve({ runs: [run] }));
  expect(result.current?.entries[0]?.run.status).toBe("replied");
});

it("retires stale action rows if the session changes during a focused refresh", async () => {
  const request = deferred<{ runs: ScheduleAttempt[] }>();
  service.runs.mockResolvedValueOnce({ runs: [run] }).mockImplementationOnce(() => request.promise);
  const { result } = renderHook(() => useAutomationRuns([task], 0));
  await act(async () => {
    await vi.advanceTimersByTimeAsync(0);
    window.dispatchEvent(new Event("focus"));
  });
  service.valid = false;
  await act(async () => request.resolve({ runs: [{ ...run, status: "running" }] }));
  expect(result.current?.entries).toEqual([]);
  expect(result.current?.failures).toEqual([task]);
  service.valid = true;
  await act(async () => {
    await vi.advanceTimersByTimeAsync(30_000);
  });
  expect(calls()).toEqual(["a", "a"]);
});

it("pages only schedules with a cursor, merges overlapping rows, and refreshes all visible pages of active runs", async () => {
  const first = { runs: [settled], before: run.id };
  const older = { ...run, id: "old", attempted_at: "2026-11-29T01:00:00Z" };
  const pending = deferred<{ runs: ScheduleAttempt[] }>();
  service.runs
    .mockResolvedValueOnce(first)
    .mockResolvedValueOnce({ runs: [settled] })
    .mockImplementationOnce(() => pending.promise)
    .mockResolvedValueOnce(first)
    .mockResolvedValueOnce({ runs: [{ ...older, status: "replied" }] });
  const { result } = renderHook(() => useAutomationRuns([task, { ...task, id: "b" }], 0));
  await act(async () => vi.advanceTimersByTimeAsync(0));
  act(() => {
    result.current?.loadMore?.();
    result.current?.loadMore?.();
  });
  expect(result.current?.loadingMore).toBe(true);
  expect(result.current?.entries).toHaveLength(2);
  expect(calls()).toEqual(["a", "b", "a"]);
  expect(service.runs.mock.calls[2]?.[5]).toBe(run.id);
  await act(async () => pending.resolve({ runs: [settled, older] }));
  expect(result.current?.entries.map(({ run }) => run.id)).toEqual([run.id, run.id, "old"]);
  expect(result.current?.loadMore).toBeUndefined();
  await act(async () => {
    window.dispatchEvent(new Event("focus"));
  });
  expect(calls()).toEqual(["a", "b", "a", "a", "a"]);
  expect(result.current?.entries.at(-1)?.run.status).toBe("replied");
});

it("retires previously loaded pages when a later page loses access", async () => {
  service.runs
    .mockResolvedValueOnce({ runs: [settled], before: run.id })
    .mockResolvedValueOnce({ runs: [settled] })
    .mockRejectedValueOnce(new Error("revoked"));
  const { result } = renderHook(() => useAutomationRuns([task, { ...task, id: "b" }], 0));
  await act(async () => vi.advanceTimersByTimeAsync(0));
  await act(async () => {
    result.current?.loadMore?.();
  });
  expect(result.current?.entries.map((row) => row.task.id)).toEqual(["b"]);
  expect(result.current?.failures).toEqual([task]);
  expect(result.current?.loadMore).toBeUndefined();
});

it("does not append a late page to a different schedule revision", async () => {
  const older = deferred<{ runs: ScheduleAttempt[] }>();
  service.runs
    .mockResolvedValueOnce({ runs: [settled], before: run.id })
    .mockImplementationOnce(() => older.promise)
    .mockResolvedValueOnce({ runs: [] });
  const { result, rerender } = renderHook(
    (config_version: string) => useAutomationRuns([{ ...task, config_version }], 0),
    { initialProps: "b".repeat(64) },
  );
  await act(async () => vi.advanceTimersByTimeAsync(0));
  const next = result.current?.loadMore;
  act(() => next?.());
  rerender("c".repeat(64));
  expect(service.runs.mock.calls[1]?.[4].aborted).toBe(true);
  await act(async () => older.resolve({ runs: [{ ...settled, id: "stale" }] }));
  expect(result.current?.entries).toEqual([]);
  await act(async () => {
    next?.();
  });
  expect(calls()).toHaveLength(3);
});

it("aborts an older-page request and drops visible rows on session invalidation", async () => {
  const older = deferred<{ runs: ScheduleAttempt[] }>();
  service.runs
    .mockResolvedValueOnce({ runs: [settled], before: run.id })
    .mockImplementationOnce(() => older.promise);
  const { result } = renderHook(() => useAutomationRuns([task], 0));
  await act(async () => vi.advanceTimersByTimeAsync(0));
  const next = result.current?.loadMore;
  act(() => next?.());
  act(() => {
    window.dispatchEvent(new Event(apiSessionInvalidEvent));
  });
  expect(service.runs.mock.calls[1]?.[4].aborted).toBe(true);
  expect(result.current?.entries).toEqual([]);
  await act(async () => older.resolve({ runs: [{ ...settled, id: "private" }] }));
  expect(result.current?.entries).toEqual([]);
  expect(result.current?.loadMore).toBeUndefined();
  expect(calls()).toHaveLength(2);
});
