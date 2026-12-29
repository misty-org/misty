import { beforeEach, it, expect, vi } from "vitest";
import type { AiInvocationRequest } from "@/features/agents/runs/invocations/invocation_request";
import { rows, settings } from "@/features/agents/tools/run-state/fake_misty_db.test_support";
import { rememberRun } from "@/features/agents/tools/run_contexts";
import { coordinate } from "./host";
import { LocalToolRejected } from "@/features/agents/tools/host";

const fixture = vi.hoisted(() => ({
  start: vi.fn(),
  resolve: vi.fn(),
  cancel: vi.fn(),
  follow: vi.fn(),
  verify: vi.fn(),
}));
vi.mock("@tauri-apps/api/core", async () => {
  const { fakeInvoke } =
    await import("@/features/agents/tools/run-state/fake_misty_db.test_support");
  return {
    invoke: (command: string, args: Record<string, string | null>) =>
      command === "agent_run_cancel" ? fixture.cancel(args.runId) : fakeInvoke(command, args),
  };
});
vi.mock("@/shared/platform/tauri", () => import("@/tests/mocks/tauri_host"));
vi.mock("@/features/agents/runs/invocations/api", () => ({
  aiSurfaceAPI: { createInvocation: fixture.start },
}));
vi.mock("@/features/agents/runs/invocations/invocation_subscription", () => ({
  readRunFollow: fixture.follow,
}));
vi.mock("@/features/agents/runs/local-run/local_run_events", () => ({
  publishLocalRunEvent: vi.fn(),
}));
vi.mock("@/features/agents/runs/local-run/delegation_target", () => ({
  resolveDelegationTargets: fixture.resolve,
  assertDelegationScope: fixture.verify,
}));
vi.mock("@/features/agents/tools/device_job", () => ({}));
const act = (
  action: string,
  args: Record<string, unknown> = {},
  runId = "parent",
  callId: string = crypto.randomUUID(),
) =>
  coordinate({
    name: "agent.orchestration",
    runId,
    callId,
    input: { action, ...args },
    signal: new AbortController().signal,
  }) as Promise<Record<string, unknown>>;
const idOf = (out: Record<string, unknown>, field: string) => (out[field] as { id: string }).id;
const startRun = async () =>
  idOf(await act("run-create", { objective: "Check the release" }), "run");
const task = async (spec: string, deps: string[] = []) =>
  idOf(await act("task-create", { spec, deps }), "task");

async function remember(
  run: string,
  options: {
    space?: string;
    chat?: string;
    owner?: string;
    parent?: string;
    plan?: boolean;
    agent?: string;
  } = {},
) {
  await rememberRun(
    run,
    options.chat ?? "thread",
    {
      windowLabel: "chat",
      agentId: options.agent ?? "main",
      spaceId: options.space ?? "alpha",
      collaborationMode: options.plan ? "plan" : "act",
    } as AiInvocationRequest,
    [],
    { account: options.owner ?? "me", parentRunId: options.parent, engineId: "claude" },
  );
}
beforeEach(async () => {
  rows.clear();
  settings.clear();
  vi.resetAllMocks();
  await remember("parent");
  fixture.follow.mockResolvedValue({ state: "running", events: [] });
  fixture.start.mockImplementation(async () => {
    const invocationId = "child-" + fixture.start.mock.calls.length;
    await remember(invocationId, { parent: "parent", chat: "child-chat" });
    return { invocationId };
  });
  fixture.resolve.mockImplementation(async (entry, tasks) =>
    tasks.map((choice: { engine: string; model: string }) => ({
      owner: entry.account,
      spaceId: entry.spaceId,
      parentRunId: entry.runId,
      engine: choice.engine,
      model: choice.model,
      mode: { kind: "edits" },
    })),
  );
});
it("remembers named runs and bindings between invocations, but isolates account, agent, Space and thread", async () => {
  const first = await startRun();
  const next = await startRun();
  await remember("later");
  expect(await act("run-list", { limit: 1 }, "later")).toMatchObject({
    runs: [{ id: next }],
    hasMore: true,
  });
  expect(await act("run-list", { before: next })).toMatchObject({ runs: [{ id: first }] });
  await act("run-use", { run: first }, "later");
  expect(await act("run-current")).toMatchObject({ run: { id: first } });
  for (const choice of [
    { owner: "other" },
    { space: "beta" },
    { space: "" },
    { chat: "another" },
    { agent: "alt" },
  ]) {
    await remember("other", choice);
    expect(await act("run-current", {}, "other")).toMatchObject({ run: null });
    await expect(act("run-show", { run: first }, "other")).rejects.toThrow("No matching");
  }
  await expect(act("run-current", { actor: "coordinator", space: "alpha" })).rejects.toThrow(
    "Invalid",
  );
  await remember("planner", { plan: true });
  await expect(act("task-create", { spec: "No" }, "planner")).rejects.toThrow("read-only");
});
it("launches once through delegation, restores a saved receipt and promotes tasks on real follow events", async () => {
  const run = await startRun();
  const t = await task("Do it");
  const next = await task("Review", [t]);
  const args = { task: t, engine: "codex", model: "gpt", requestId: "req-1" };
  const [first, again] = await Promise.all([act("dispatch", args), act("dispatch", args)]);
  expect(first).toEqual(again);
  const dispatch = idOf(first!, "dispatch");
  expect(fixture.start).toHaveBeenCalledTimes(1);
  expect(fixture.start).toHaveBeenCalledWith(
    expect.objectContaining({
      parentRunId: "parent",
      spaceId: "alpha",
      prompt: expect.stringContaining(dispatch),
      delegationTarget: expect.objectContaining({ engine: "codex", model: "gpt" }),
    }),
  );
  expect(await act("request-show", { requestId: "req-1" })).toMatchObject({
    state: "completed",
    receipt: { dispatch: { id: dispatch, workerId: "child-1" } },
  });
  expect(await act("brief", { dispatch })).toMatchObject({
    spec: "Do it",
    brief: expect.stringContaining(dispatch),
  });
  await expect(act("task-update", { task: t, status: "completed" })).rejects.toThrow(
    "active worker",
  );
  await expect(act("reset", { scope: "tasks", run })).rejects.toThrow("Settle");
  fixture.follow.mockResolvedValue({
    state: "completed",
    events: [{ type: "assistant.message", text: "done" }],
  });
  expect(await act("worker-read", { dispatch })).toMatchObject({
    answer: "done",
    worker: { status: "completed" },
  });
  expect(await act("task-list", { ready: true })).toMatchObject({ tasks: [{ id: next }] });
  expect(await act("dispatch", args)).toEqual(first);
  await act("reset", { scope: "tasks", run });
  expect(await act("dispatch", args)).toMatchObject({ cleared: true });
  expect(fixture.start).toHaveBeenCalledTimes(1);
});
it("retains the original dispatch on an ambiguous launch and never substitutes another parent", async () => {
  const args = { spec: "Work", requestId: "unknown" };
  fixture.start.mockRejectedValueOnce(new Error("lost response"));
  await expect(act("worker-start", args)).rejects.toThrow("lost response");
  const receipt = await act("request-show", { requestId: "unknown" });
  expect(receipt.state).toBe("pending");
  await remember("later");
  await expect(act("worker-start", args, "later")).rejects.toThrow("different invocation");
  const result = await act("worker-start", args);
  expect(idOf(result, "dispatch")).toBe(receipt.dispatch);
  expect(fixture.start.mock.calls[0]?.[0].idempotencyKey).toBe(
    fixture.start.mock.calls[1]?.[0].idempotencyKey,
  );
  expect(await act("worker-list")).toMatchObject({ workers: [{ id: receipt.dispatch }] });
});
it("records a definitive preflight refusal without starting a worker", async () => {
  fixture.resolve.mockRejectedValueOnce(new LocalToolRejected("invalid_request", "CLI disabled"));
  const args = { spec: "Run", engine: "missing", requestId: "x" };
  expect(await act("worker-start", args)).toMatchObject({
    error: "CLI disabled",
    dispatch: { status: "failed" },
  });
  expect(await act("worker-start", args)).toMatchObject({ error: "CLI disabled" });
  expect(fixture.start).not.toHaveBeenCalled();
});
it("routes private questions only between a live dispatch and its coordinator", async () => {
  const dispatch = idOf(await act("worker-start", { spec: "Plan" }), "dispatch");
  const second = idOf(await act("worker-start", { spec: "Check" }), "dispatch");
  await expect(act("run-list", {}, "child-1")).rejects.toThrow("coordinator");
  await expect(act("brief", { dispatch: second }, "child-1")).rejects.toThrow("own brief");
  await expect(act("send", { to: second, body: "Leak" }, "child-1")).rejects.toThrow("Address");
  const { message } = await act("ask", { to: "coordinator", body: "Which?" }, "child-1");
  expect(await act("inbox", {}, "child-2")).toMatchObject({ messages: [] });
  expect(await act("check")).toMatchObject({ messages: [{ from: dispatch, body: "Which?" }] });
  expect(await act("check")).toMatchObject({ messages: [] });
  await act("reply", { message, body: "A" });
  await expect(act("reply", { message, body: "B" })).rejects.toThrow("cannot be answered");
  expect(await act("inbox", {}, "child-1")).toMatchObject({
    messages: [{ body: "A", replyTo: message }],
  });
  await expect(act("worker-stop", { dispatch, workerId: "child-2" })).rejects.toThrow(
    "does not belong",
  );
  expect(fixture.cancel).not.toHaveBeenCalled();
});
it("guards single-worker stop and does not disturb the other assignment", async () => {
  const dispatch = idOf(await act("worker-start", { spec: "First" }), "dispatch");
  const other = idOf(await act("worker-start", { spec: "Second" }), "dispatch");
  fixture.follow.mockImplementation(async (id) => ({
    state: fixture.cancel.mock.calls.some(([stopped]) => stopped === id) ? "canceled" : "running",
    events: [],
  }));
  expect(await act("worker-stop", { dispatch, workerId: "child-1" })).toMatchObject({
    outcome: "stopped",
  });
  expect(await act("worker-show", { dispatch: other })).toMatchObject({
    dispatch: { status: "dispatched" },
  });
  expect(fixture.cancel).toHaveBeenCalledExactlyOnceWith("child-1");
});
it("fences abandoned workers and refuses to infer that a process exited", async () => {
  const dispatch = idOf(await act("worker-start", { spec: "Build" }), "dispatch");
  expect(await act("worker-abandon", { dispatch })).toMatchObject({
    dispatch: { abandoned: true },
  });
  expect(fixture.cancel).not.toHaveBeenCalled();
  await expect(act("inbox", {}, "child-1")).rejects.toThrow("No active");
  await expect(act("send", { to: dispatch, body: "Wait" })).rejects.toThrow("no longer");
  await expect(act("worker-release", { dispatch })).rejects.toThrow("confirmed exit");
  fixture.follow.mockResolvedValue({ state: "completed", events: [] });
  expect(await act("task-list")).toMatchObject({ tasks: [{ status: "blocked" }] });
  expect(await act("worker-release", { dispatch })).toMatchObject({ state: "released" });
});

it("keeps repeated provider call IDs separate across invocations of the same thread", async () => {
  const a = await act("run-create", { objective: "First" }, "parent", "0");
  await remember("next");
  const b = await act("run-create", { objective: "Second" }, "next", "0");
  expect(a.requestId).not.toBe(b.requestId);
  expect(await act("run-create", { objective: "First" }, "parent", "0")).toEqual(a);
  expect(await act("run-list")).toMatchObject({
    runs: [{ objective: "Second" }, { objective: "First" }],
  });
});

it("holds abandoned work until confirmed exit and fences a second parent", async () => {
  const run = await startRun();
  const id = await task("Review");
  const dispatch = idOf(await act("dispatch", { task: id }), "dispatch");
  expect(fixture.start.mock.calls[0][0].prompt).toContain("orchestration_check");
  expect(fixture.start.mock.calls[0][0].prompt).not.toContain("no one to ask");
  await remember("next");
  await expect(act("worker-abandon", { dispatch }, "next")).rejects.toThrow("owned");
  await act("worker-abandon", { dispatch });
  await expect(act("reset", { run, scope: "all" })).rejects.toThrow("Settle");
  await expect(act("task-update", { task: id, status: "ready" })).rejects.toThrow("active worker");
  fixture.follow.mockResolvedValue({ state: "canceled", events: [] });
  expect(await act("task-update", { task: id, status: "ready" })).toMatchObject({
    task: { status: "ready" },
  });
});

it("paginates, filters, peeks and acknowledges only the addressed delivery", async () => {
  const dispatch = idOf(await act("worker-start", { spec: "Inspect" }), "dispatch");
  for (const body of ["first", "second"])
    await act("send", { to: dispatch, body, type: "handoff" });
  await act("ask", { to: dispatch, body: "Ready?" });
  const page = await act("inbox", { limit: 2 }, "child-1");
  expect(page).toMatchObject({ hasMore: true, messages: [{ body: "second" }, { body: "Ready?" }] });
  expect(await act("inbox", { before: page.before }, "child-1")).toMatchObject({
    hasMore: false,
    messages: [{ body: "first" }],
  });
  await expect(act("check", { all: true, peek: true }, "child-1")).rejects.toThrow("Choose one");
  expect(await act("check", { peek: true }, "child-1")).toMatchObject({
    count: 3,
    deliveryId: null,
  });
  const args = { requestId: "batch", types: ["question"] };
  const batch = await act("check", args, "child-1");
  expect(batch).toMatchObject({ count: 1, messages: [{ type: "question", read: true }] });
  expect(await act("check", args, "child-1")).toEqual(batch);
  await expect(act("check", { ack: batch.deliveryId })).rejects.toThrow("does not belong");
  expect(await act("check", { ack: batch.deliveryId, limit: 1 }, "child-1")).toMatchObject({
    acknowledged: batch.deliveryId,
    count: 1,
    hasMore: true,
  });
  expect(await act("check", { all: true }, "child-1")).toMatchObject({ count: 3 });
  expect(await act("check", {}, "child-1")).toMatchObject({ messages: [{ body: "second" }] });
});

it("waits in the assigned run, times out without duplicate reads and respects cancellation", async () => {
  const run = await startRun();
  await act("worker-start", { spec: "Look" });
  const pending = act("check", { wait: true, timeoutMs: 3000 });
  await new Promise((resolve) => setTimeout(resolve, 30));
  await startRun();
  await act("send", { to: "coordinator", body: "Here" }, "child-1");
  expect(await pending).toMatchObject({
    runId: run,
    timedOut: false,
    messages: [{ body: "Here" }],
  });
  expect(await act("check", { run, wait: true, timeoutMs: 5 })).toMatchObject({
    timedOut: true,
    count: 0,
  });
  const cancel = new AbortController();
  const canceled = coordinate({
    runId: "parent",
    name: "agent.orchestration",
    callId: "cancel",
    input: { action: "check", wait: true, run },
    signal: cancel.signal,
  });
  await new Promise((resolve) => setTimeout(resolve, 20));
  cancel.abort();
  await expect(canceled).rejects.toMatchObject({ name: "AbortError" });
  await act("send", { to: "coordinator", body: "Later" }, "child-1");
  expect(await act("check", { run })).toMatchObject({ messages: [{ body: "Later" }] });
});
it("does not read worker output when its saved owner no longer matches the assignment", async () => {
  const dispatch = idOf(await act("worker-start", { spec: "Build" }), "dispatch");
  await remember("child-1", { parent: "parent", space: "beta" });
  fixture.follow.mockClear();
  expect(await act("worker-read", { dispatch })).toMatchObject({ worker: { id: dispatch } });
  expect(fixture.follow).not.toHaveBeenCalled();
});
it("rejects altered prefixes, cross-worker cursors and child transcript reads, allowing new replies", async () => {
  const dispatch = idOf(await act("worker-start", { spec: "Research" }), "dispatch");
  const other = idOf(await act("worker-start", { spec: "Review" }), "dispatch");
  const reply = (...texts: string[]) =>
    fixture.follow.mockResolvedValue({
      state: "running",
      events: texts.map((text) => ({ type: "assistant.message", text })),
    });
  reply("one");
  const { cursor } = await act("worker-read", { dispatch });
  reply("one", "two");
  expect(await act("worker-read", { dispatch, cursor })).toMatchObject({
    transcript: { messages: [{ text: "two" }] },
  });
  await expect(act("worker-read", { dispatch: other, cursor })).rejects.toThrow(
    "different Dispatch",
  );
  await expect(act("worker-read", { dispatch, cursor }, "child-1")).rejects.toThrow("coordinator");
  reply("changed", "two");
  await expect(act("worker-read", { dispatch, cursor })).rejects.toThrow("output changed");
});
it("marks a bounded archive incomplete, keeps the newest answer and clears it on reset", async () => {
  const run = await startRun();
  const dispatch = idOf(await act("worker-start", { spec: "Long" }), "dispatch");
  fixture.follow.mockResolvedValue({
    state: "completed",
    events: [
      { type: "assistant.message", text: "x".repeat(50000) },
      { type: "assistant.message", text: "Final" },
    ],
  });
  const result = await act("worker-read", { dispatch });
  expect(result).toMatchObject({
    answer: "Final",
    contentComplete: false,
    transcript: { limited: true },
  });
  expect(result.warnings).toHaveLength(1);
  await act("reset", { run, scope: "tasks" });
  await expect(act("worker-read", { dispatch, cursor: result.cursor })).rejects.toThrow(
    "No matching item",
  );
});

it("settles a pending stop receipt only after a verified terminal outcome", async () => {
  const dispatch = idOf(await act("worker-start", { spec: "Wait" }), "dispatch");
  fixture.cancel.mockRejectedValueOnce(new Error("lost cancellation reply"));
  const args = { dispatch, workerId: "child-1", requestId: "stop-once" };
  await expect(act("worker-stop", args)).rejects.toThrow("lost cancellation reply");
  expect(await act("request-show", { requestId: args.requestId })).toMatchObject({
    state: "pending",
  });
  fixture.follow.mockResolvedValue({ state: "canceled", events: [] });
  expect(await act("request-show", { requestId: args.requestId })).toMatchObject({
    state: "completed",
    receipt: { outcome: "stopped" },
  });
  expect(await act("worker-stop", args)).toMatchObject({ outcome: "stopped" });
  expect(fixture.cancel).toHaveBeenCalledTimes(1);
});

it("recovers completion mail once and allows an explicitly reviewed follow-up to a released worker", async () => {
  const dispatch = idOf(
    await act("worker-start", { engine: "codex", model: "gpt-5", spec: "Inspect" }),
    "dispatch",
  );
  fixture.follow.mockImplementation(async (id) =>
    id === "child-1"
      ? {
          state: "completed",
          events: [{ type: "assistant.message", text: "See $skill and report" }],
        }
      : { state: "running", events: [] },
  );
  expect(await act("check", { types: ["worker_done"] })).toMatchObject({
    count: 1,
    messages: [{ from: dispatch, outcome: "completed" }],
  });
  expect(await act("check", { types: ["worker_done"] })).toMatchObject({ count: 0 });
  await act("worker-release", { dispatch });
  const args = { to: "dispatch:" + dispatch, body: "Please verify", requestId: "continue" };
  await expect(act("send", args)).rejects.toThrow("followUp");
  const next = await act("send", { ...args, followUp: true });
  const nextId = idOf(next, "dispatch");
  expect(next).toMatchObject({
    dispatch: {
      followUpOf: dispatch,
      workerId: "child-2",
      engine: "codex",
      model: "gpt-5",
      browser: false,
    },
  });
  expect((await act("brief", { dispatch: nextId })).brief).toContain("See \\u0024skill and report");
  expect(await act("worker-show", { dispatch })).toMatchObject({
    dispatch: { nextDispatch: nextId },
  });
  expect(await act("send", { ...args, followUp: true })).toEqual(next);
  expect(await act("send", { to: dispatch, body: "Update" })).toMatchObject({ to: nextId });
  expect(await act("inbox", {}, "child-2")).toMatchObject({ messages: [{ body: "Update" }] });
  await expect(
    act("send", { to: "coordinator", followUp: true, body: "Spawn" }, "child-2"),
  ).rejects.toThrow("coordinator");
  expect(fixture.start).toHaveBeenCalledTimes(2);
});

it("wakes a waiting coordinator on worker completion without a separate status poll", async () => {
  const dispatch = idOf(await act("worker-start", { spec: "Test" }), "dispatch");
  fixture.follow
    .mockResolvedValueOnce({ state: "running", events: [] })
    .mockResolvedValue({ state: "completed", events: [] });
  expect(await act("check", { types: ["worker_done"], wait: true, timeoutMs: 3500 })).toMatchObject(
    { count: 1, timedOut: false, messages: [{ from: dispatch, outcome: "completed" }] },
  );
});
