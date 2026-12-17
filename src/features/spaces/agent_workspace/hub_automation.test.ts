import { deferred } from "@/tests/deferred";
import { loadAutomationRuns } from "./use_automation_runs";
import { expect, it, vi } from "vitest";
import {
  hubAutomation,
  reviewSteps,
  workflowTemplates,
  workflowThreads,
  type WorkflowRun,
} from "./hub_automation";
const request = vi.hoisted(() => vi.fn());
vi.mock("@/features/spaces/api/api", () => ({ spaceRequest: request }));
it("targets an authorized computer and submits the exact workflow step", async () => {
  await hubAutomation.start("space", "channel", "mac", workflowTemplates[0]!);
  expect(request).toHaveBeenLastCalledWith(
    "/spaces/space/workflows/runs",
    expect.objectContaining({ method: "POST" }),
  );
  expect(JSON.parse(request.mock.calls.at(-1)![1].body)).toMatchObject({
    channel_id: "channel",
    target_device_id: "mac",
    steps: [{ name: "Prepare review summary" }, { needs_review: true }],
  });
  await hubAutomation.decide("space", "id", "step-2", false);
  expect(request).toHaveBeenLastCalledWith("/spaces/space/workflows/runs/id/approve", {
    method: "POST",
    body: JSON.stringify({ approved: false, step_id: "step-2" }),
  });
});
it("keeps schedule failures visible and never resubmits server-only attributes", async () => {
  const task = {
    name: "Review",
    channel_id: "ch",
    target_device_id: "host",
    schedule: "@daily",
    message: "Review this",
    enabled: false,
  };
  request.mockRejectedValueOnce(new Error("offline"));
  await expect(
    hubAutomation.save("space", { ...task, ...{ created_by: "hidden" } }, "id", "a".repeat(64)),
  ).rejects.toThrow("offline");
  expect(JSON.parse(request.mock.calls.at(-1)![1].body)).toEqual(task);
  expect(request.mock.calls.at(-1)![1].headers).toEqual({ "If-Match": '"' + "a".repeat(64) + '"' });
});

it("never downgrades missing or malformed schedule versions to unrestricted writes", async () => {
  const count = request.mock.calls.length;
  const task = {
    name: "Review",
    channel_id: "ch",
    schedule: "@daily",
    message: "Review this",
    enabled: false,
  };
  await expect(hubAutomation.save("space", task, "id")).rejects.toThrow("Refresh schedules");
  await expect(hubAutomation.remove("space", "id", "*")).rejects.toThrow("Refresh schedules");
  await expect(hubAutomation.runNow("space", "id", "")).rejects.toThrow("Refresh schedules");
  expect(request.mock.calls).toHaveLength(count);
});

it("limits dashboard reads to four schedules and aborts the queue on departure", async () => {
  const pending = deferred<{ runs: [] }>();
  const controller = new AbortController();
  const initialCount = request.mock.calls.length;
  request.mockReturnValue(pending.promise);
  const result = loadAutomationRuns(
    Array.from({ length: 8 }, (_, index) => ({
      space_id: "space",
      id: String(index),
      channel_id: "agent",
      config_version: "d".repeat(64),
    })),
    controller.signal,
  );
  expect(request.mock.calls.length - initialCount).toBe(4);
  controller.abort();
  pending.resolve({ runs: [] });
  const state = await result;
  expect(state.runsByRowKey.size).toBe(0);
  expect(state.failures.size).toBe(0);
  expect(request.mock.calls.length - initialCount).toBe(4);
});

it("refuses foreign cursors, repeated pages and cancelled history requests", async () => {
  const row = { id: "a", steps: [] };
  request.mockResolvedValueOnce({ runs: [row], before: "b" });
  await expect(hubAutomation.workflows("space")).rejects.toThrow(/cursor/);
  request
    .mockResolvedValueOnce({ runs: [row], before: "a" })
    .mockResolvedValueOnce({ runs: [row] });
  await expect(hubAutomation.workflows("space", undefined, 2)).rejects.toThrow(/history|Duplicate/);
  const controller = new AbortController();
  controller.abort();
  await expect(hubAutomation.workflows("space", controller.signal, 2)).rejects.toMatchObject({
    name: "AbortError",
  });
});

it("rejects stale, mismatched and unverified cancel responses", async () => {
  const task = {
    id: "task",
    name: "Run",
    channel_id: "channel",
    space_id: "space",
    created_by: "owner",
    schedule: "@daily",
    message: "Review",
    enabled: true,
    config_version: "a".repeat(64),
  };
  const run = {
    id: "attempt",
    channel_id: task.channel_id,
    thread_id: "thread",
    automatic: true,
    attempted_at: "2026-12-16T13:00:00Z",
    status: "running" as const,
  };
  const before = request.mock.calls.length;
  await expect(hubAutomation.cancelRun(task, { ...run, status: "replied" })).rejects.toThrow(
    "Refresh",
  );
  await expect(hubAutomation.cancelRun(task, { ...run, id: ".." })).rejects.toThrow("Refresh");
  await expect(
    hubAutomation.cancelRun({ ...task, config_version: undefined }, run),
  ).rejects.toThrow("Refresh");
  expect(request.mock.calls).toHaveLength(before);
  request.mockResolvedValueOnce({ ...run, status: "canceled", thread_id: "other" });
  await expect(hubAutomation.cancelRun(task, run)).rejects.toThrow("confirm");
});
it("keeps each 100-row page scoped to the channel, reviewed version and last returned attempt", async () => {
  request.mockReset();
  const signal = new AbortController().signal;
  const version = "d".repeat(64);
  const page = (before?: string) =>
    hubAutomation.scheduleRuns("space", "schedule", "channel", version, signal, before);
  const runs = Array.from({ length: 100 }, (_, i) => ({
    id: "run_" + i,
    channel_id: "channel",
    automatic: true,
    status: "replied",
    attempted_at: "2026-11-01T02:00:00Z",
  }));
  request.mockResolvedValueOnce({ runs, before: "run_99" }).mockResolvedValueOnce({ runs: [] });
  const initial = await page();
  expect(initial.runs).toHaveLength(100);
  await page(initial.before);
  expect(request.mock.calls.flatMap(([path]) => path)).toEqual([
    "/spaces/space/schedules/schedule/runs?limit=100",
    "/spaces/space/schedules/schedule/runs?limit=100&before=run_99",
  ]);
  for (const [, options] of request.mock.calls)
    expect(options).toMatchObject({
      headers: { "If-Match": '"' + version + '"' },
      signal,
      cache: "no-store",
    });
  for (const result of [
    { runs, before: "foreign" },
    { runs: [], before: "cursor" },
    { runs: [...runs, runs[0]] },
    { runs: [{ ...runs[0], channel_id: "foreign" }] },
  ]) {
    request.mockResolvedValueOnce(result);
    await expect(page()).rejects.toThrow(/history|cursor/);
  }
  request.mockResolvedValueOnce({ runs, before: "run_99" });
  await expect(page("run_99")).rejects.toThrow(/cursor/);
  const count = request.mock.calls.length;
  await expect(page("../other")).rejects.toThrow(/cursor/);
  expect(request.mock.calls.length).toBe(count);
});

it("counts only the reviewed branch and refuses ambiguous thread destinations", () => {
  const run: WorkflowRun = {
    space_id: "space",
    created_by: "me",
    channel_id: "private",
    target_device_id: "mac",
    id: "id",
    workflow_id: "check",
    workflow_name: "Checks",
    started_at: "now",
    status: "waiting_approval",
    pending_approval: { step_id: "a", thread_id: "one", title: "Check", details: "Audit" },
    steps: [
      {
        id: "a",
        name: "Check",
        message: "Audit",
        needs_review: true,
        branch: 1,
        thread_id: "one",
        status: "waiting_approval",
      },
      {
        id: "aa",
        name: "Continue",
        message: "Continue",
        branch: 1,
        thread_id: "one",
        status: "pending",
      },
      { id: "b", name: "Docs", message: "Read", branch: 2, thread_id: "two", status: "queued" },
    ],
  };
  expect(reviewSteps(run).map((s) => s.id)).toEqual(["a", "aa"]);
  expect(
    reviewSteps({ ...run, pending_approval: { ...run.pending_approval!, thread_id: "two" } }),
  ).toEqual([]);
  for (const bad of [
    { ...run, thread_id: "one" },
    { ...run, target_device_id: undefined },
    ...[
      { branch: 1 },
      { thread_id: "one" },
      { thread_id: "../two" },
      { id: "a" },
      { branch: 3 },
    ].map((patch) => ({
      ...run,
      steps: run.steps.map((s, i) => (i === 2 ? { ...s, ...patch } : s)),
    })),
  ]) {
    expect(workflowThreads(bad)).toBeNull();
    expect(reviewSteps(bad)).toEqual([]);
  }
});
