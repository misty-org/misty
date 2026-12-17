import { readFileSync } from "node:fs";
import { beforeEach, it, expect, vi } from "vitest";
import type { AiInvocationRequest } from "@/features/agents/runs/invocations/invocation_types";
import { rows, settings } from "@/features/agents/tools/run-state/fake_misty_db.test_support";
import { rememberRun } from "@/features/agents/tools/run_contexts";
import { nativeCatalog } from "./contract";
import { coordinate, threadRuns } from "./host";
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
it("keeps native help and safety declarations synced to the actual strict commands", () => {
  expect(JSON.parse(readFileSync("src-tauri/src/engines/orchestration.json", "utf8"))).toEqual(
    nativeCatalog(),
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
it("queues dependency chains, enforces all pending gates and fences duplicate mutations across windows", async () => {
  const run = await startRun();
  const a = await task("**Audit** [files](folder)");
  const b = await task("Report", [a]);
  const gate = idOf(await act("gate-create", { task: b, question: "Which format?" }), "gate");
  const gate2 = idOf(await act("gate-create", { task: b, question: "What language?" }), "gate");
  await act("gate-resolve", { gate, resolution: "CSV" });
  await expect(act("gate-resolve", { gate, resolution: "HTML" })).rejects.toThrow(
    "different answer",
  );
  await expect(act("dispatch", { task: b })).rejects.toThrow("Only ready");
  const signal = new AbortController().signal;
  const result = await threadRuns("parent", "thread", signal, {
    run,
    gate: gate2,
    resolution: "English",
  });
  expect(result.runs[0]?.tasks).toMatchObject([
    { status: "ready", taskTitle: "Audit files" },
    { status: "pending" },
  ]);
  await expect(threadRuns("parent", "other", signal)).rejects.toThrow("conversation");
  await act("task-update", { task: a, status: "completed", result: "ok" });
  expect(await act("task-list", { ready: true })).toMatchObject({
    tasks: [{ id: b, status: "ready" }],
  });
  const attempts = await Promise.all(
    Array.from({ length: 4 }, () => act("task-create", { requestId: "same", spec: "Task" })),
  );
  expect(new Set(attempts.map((v) => idOf(v, "task"))).size).toBe(1);
  expect(await act("task-list")).toMatchObject({ count: 3 });
  await expect(act("task-create", { requestId: "same", spec: "Different" })).rejects.toThrow(
    "different arguments",
  );
  await startRun();
  await expect(task("Cross-run", [a])).rejects.toThrow("No matching");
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

it("keeps the 32 pinned command names in the local contract", () => {
  // Pinned handler-group-manifest.ts at 298e0587. The cross-repo verifier checks the live pin.
  const actions = [
    "run-create",
    "run-use",
    "run-current",
    "run-list",
    "run-show",
    "send",
    "check",
    "reply",
    "inbox",
    "task-create",
    "task-list",
    "task-update",
    "worker-start",
    "worker-show",
    "worker-read",
    "worker-stop",
    "approve",
    "deny",
    "worker-abandon",
    "worker-release",
    "worker-keep-open",
    "worker-retain",
    "worker-list",
    "dispatch",
    "ask",
    "dispatch-show",
    "brief",
    "request-show",
    "gate-create",
    "gate-resolve",
    "gate-list",
    "reset",
  ];
  expect(actions).toHaveLength(32);
  expect(
    nativeCatalog()
      .map((row) => row.action)
      .sort(),
  ).toEqual(actions.sort());
});
it("leaves coordinated workers available on parent success but always honors explicit Stop", async () => {
  const { cancelSubAgentsOf } = await import("@/features/agents/tools/delegation_runs");
  const dispatch = idOf(await act("worker-start", { spec: "Investigate" }), "dispatch");
  expect(await act("worker-retain", { dispatch })).toMatchObject({ state: "retained" });
  await cancelSubAgentsOf("parent", "me", true);
  expect(fixture.cancel).not.toHaveBeenCalled();
  await expect(act("worker-release", { dispatch })).rejects.toThrow("confirmed exit");
  await cancelSubAgentsOf("parent");
  expect(fixture.cancel).toHaveBeenCalledExactlyOnceWith("child-1");
  fixture.follow.mockResolvedValue({
    state: "completed",
    events: [{ type: "assistant.message", text: "Ready" }],
  });
  const signal = new AbortController().signal;
  expect((await threadRuns("parent", "thread", signal)).runs[0]?.retained).toMatchObject([
    { id: dispatch, result: "Ready" },
  ]);
  expect(await act("worker-release", { dispatch })).toMatchObject({ state: "released" });
  expect(await act("worker-release", { dispatch })).toMatchObject({ state: "already_released" });
  expect((await threadRuns("parent", "thread", signal)).runs[0]?.retained).toHaveLength(0);
  expect(await act("worker-read", { dispatch })).toMatchObject({ answer: "Ready" });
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
it("relays a recommendation only for the current request and never grants an approval from MCP", async () => {
  const dispatch = idOf(await act("worker-start", { spec: "Check" }), "dispatch");
  const approval = {
    type: "approval_request",
    id: "event",
    requestId: "approval:1",
    turnId: "child-1",
    kind: "command",
    status: "waiting",
    prompt: "Run tests?",
    options: [],
  };
  fixture.follow.mockResolvedValue({
    state: "running",
    events: [{ type: "engine.items", output: { type: "item_upserted", data: approval } }],
  });
  const args = { dispatch, prompt: "approval:1", reason: "Tests are useful" };
  await expect(act("approve", { ...args, prompt: "stale" })).rejects.toThrow("no longer waiting");
  expect(await act("approve", args)).toMatchObject({ state: "awaiting_person" });
  const history = await threadRuns("parent", "thread", new AbortController().signal);
  expect(history.runs[0]?.waiting).toMatchObject([
    { workerId: "child-1", advice: { choice: "approve", reason: args.reason } },
  ]);
  fixture.follow.mockResolvedValue({ state: "running", events: [] });
  await expect(act("deny", args)).rejects.toThrow("no longer waiting");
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
  expect(fixture.start.mock.calls[0][0].prompt).toContain("orchestration tool");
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
it("restores read-only history after context expiry without reviving prompts or permissions", async () => {
  const run = await startRun();
  const id = await task("Check");
  const gate = idOf(await act("gate-create", { task: id, question: "Proceed?" }), "gate");
  const expected = { account: "me", spaceId: "alpha", agentId: "main" };
  const signal = new AbortController().signal;
  await expect(
    threadRuns("parent", "thread", signal, undefined, { ...expected, agentId: "wrong" }),
  ).rejects.toThrow("conversation");
  settings.clear();
  expect((await threadRuns("parent", "thread", signal, undefined, expected)).runs[0]).toMatchObject(
    {
      historical: true,
      waiting: [],
      gates: [{ id: gate, status: "pending" }],
    },
  );
  await expect(
    threadRuns("parent", "thread", signal, { run, gate, resolution: "yes" }, expected),
  ).rejects.toThrow("conversation");
  expect(
    (await threadRuns("parent", "thread", signal, undefined, { ...expected, spaceId: "beta" }))
      .runs,
  ).toEqual([]);
  expect(fixture.follow).not.toHaveBeenCalled();
});
it("does not read worker output when its saved owner no longer matches the assignment", async () => {
  const dispatch = idOf(await act("worker-start", { spec: "Build" }), "dispatch");
  await remember("child-1", { parent: "parent", space: "beta" });
  fixture.follow.mockClear();
  expect(await act("worker-read", { dispatch })).toMatchObject({ worker: { id: dispatch } });
  expect(fixture.follow).not.toHaveBeenCalled();
});
it("filters gates, reports the effective CLI and retains a worker through the keep-open alias", async () => {
  await startRun();
  const id = await task("Review");
  const gate = idOf(await act("gate-create", { task: id, question: "Target?" }), "gate");
  expect(await act("gate-list", { task: id, status: "pending" })).toMatchObject({
    gates: [{ id: gate }],
  });
  await act("gate-resolve", { gate, resolution: "desktop" });
  expect(await act("gate-list", { status: "pending" })).toMatchObject({ gates: [] });
  const dispatch = idOf(await act("dispatch", { task: id }), "dispatch");
  expect(await act("dispatch-show", { dispatch })).toMatchObject({
    task: { id },
    dispatch: { engine: "claude", workerId: "child-1" },
  });
  expect(await act("worker-keep-open", { dispatch })).toMatchObject({ state: "retained" });
  const history = await threadRuns("parent", "thread", new AbortController().signal);
  expect(history.runs[0].retained).toMatchObject([{ engine: "claude", id: dispatch }]);
});

it("pages only assistant text and keeps a released transcript available across invocations", async () => {
  const dispatch = idOf(await act("worker-start", { spec: "Read", keepOpen: true }), "dispatch");
  const long = "a".repeat(5999) + "🧭" + "b".repeat(400);
  fixture.follow.mockResolvedValue({
    state: "completed",
    events: [
      { type: "assistant.message", text: "Progress" },
      { type: "assistant.message", text: long },
    ],
  });
  const page = await act("worker-read", { dispatch, limit: 1, source: "transcript" });
  expect(page).toMatchObject({
    source: "transcript",
    hasMore: true,
    transcript: { messages: [{ role: "assistant", text: "Progress" }] },
  });
  const shown = (await threadRuns("parent", "thread", new AbortController().signal)).runs[0]
    ?.retained[0];
  expect(shown).toMatchObject({ result: long, earlier: ["Progress"], partial: false });
  expect(JSON.stringify(await act("worker-list"))).not.toContain("Progress");
  await act("worker-release", { dispatch });
  await remember("next-parent");
  fixture.follow.mockRejectedValue(new Error("The session has expired"));
  const second = await act("worker-read", { dispatch, cursor: page.cursor }, "next-parent");
  expect(second).toMatchObject({
    archived: true,
    hasMore: true,
    transcript: { messages: [{ text: "a".repeat(5999), more: true }] },
  });
  const third = await act("worker-read", { dispatch, cursor: second.cursor }, "next-parent");
  expect(third).toMatchObject({
    archived: true,
    hasMore: false,
    transcript: { messages: [{ text: "🧭" + "b".repeat(400), continued: true }] },
  });
  expect(await act("worker-read", { dispatch, cursor: third.cursor }, "next-parent")).toMatchObject(
    { hasMore: false, transcript: { messages: [] } },
  );
  await expect(
    act("worker-read", { dispatch, cursor: page.cursor, source: "terminal" }),
  ).rejects.toThrow("transcript only");
  await expect(act("worker-read", { dispatch, cursor: "owr1_bad" })).rejects.toThrow("invalid");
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

it("records owner acknowledgement on the exact terminal result without changing agent mail or task state", async () => {
  const dispatch = idOf(
    await act("worker-start", { spec: "Check fixtures", engine: "codex", model: "gpt-5" }),
    "dispatch",
  );
  const signal = new AbortController().signal;
  const expected = { account: "me", spaceId: "alpha", agentId: "main" };
  const read = () => threadRuns("parent", "thread", signal, undefined, expected);
  expect((await read()).runs[0]?.results).toEqual([]);
  fixture.follow.mockResolvedValue({
    state: "failed",
    events: [
      { type: "invocation.failed", error: "Fixture assertion" },
      { type: "assistant.message", text: "One partial result" },
    ],
  });
  const first = (await read()).runs[0]!;
  const result = first.results[0]!;
  expect(result).toMatchObject({
    dispatchId: dispatch,
    state: "failed",
    acknowledged: false,
    reason: "Fixture assertion",
    message: "One partial result",
  });
  const selected = { run: first.id, dispatchId: dispatch, settlement: result.settlement };
  const review = (acknowledged: boolean) =>
    threadRuns("parent", "thread", signal, { acknowledged, settlements: [selected] }, expected);
  const changed = (await review(true)).runs[0]!;
  expect(changed.results[0]?.acknowledged).toBe(true);
  expect(changed.tasks).toEqual(first.tasks);
  expect((await read()).runs[0]?.results[0]?.acknowledged).toBe(true);
  expect(await act("worker-show", { dispatch })).not.toHaveProperty("dispatch.dockReview");
  expect(await act("check", { types: ["worker_done"], peek: true })).toMatchObject({ count: 1 });
  expect((await review(false)).runs[0]?.results[0]?.acknowledged).toBe(false);
  expect(fixture.start).toHaveBeenCalledTimes(1);
  expect(fixture.cancel).not.toHaveBeenCalled();
  await act("worker-release", { dispatch });
  await expect(review(true)).rejects.toThrow("result changed");
  expect((await read()).runs[0]?.results).toHaveLength(0);
});

it("rejects a mixed stale batch atomically, including across scopes and abandoned-but-active workers", async () => {
  const signal = new AbortController().signal;
  const read = () => threadRuns("parent", "thread", signal);
  const id = idOf(await act("worker-start", { spec: "Check" }), "dispatch");
  await act("worker-abandon", { dispatch: id });
  expect((await read()).runs[0]?.results).toHaveLength(0);
  fixture.follow.mockResolvedValue({ state: "failed", events: [] });
  const failure = (await read()).runs[0]!.results[0]!;
  expect(failure.state).toBe("unexpected");
  const { run, dispatchId, settlement } = failure;
  const item = { run, dispatchId, settlement };
  const change = { acknowledged: true, settlements: [item] };
  const update = (settlements: (typeof item)[]) =>
    threadRuns("parent", "thread", signal, { ...change, settlements });
  await expect(update([{ ...item, settlement: "earlier" }])).rejects.toThrow("result changed");
  await expect(update([item, { ...item, dispatchId: "another" }])).rejects.toThrow(
    "result changed",
  );
  await expect(update([item, item])).rejects.toThrow("result changed");
  await expect(
    threadRuns("parent", "thread", signal, change, {
      account: "them",
      spaceId: "alpha",
      agentId: "main",
    }),
  ).rejects.toThrow("conversation");
  await expect(
    threadRuns("parent", "thread", signal, {
      ...change,
      verify: () => {
        throw new Error("Changed window");
      },
    }),
  ).rejects.toThrow("Changed window");
  expect((await read()).runs[0]!.results[0]?.acknowledged).toBe(false);
  expect((await update([item])).runs[0]!.results[0]?.acknowledged).toBe(true);
  expect(fixture.cancel).not.toHaveBeenCalled();
});

it.each(["completed", "canceled"])(
  "presents %s workers in history without allowing failure acknowledgement",
  async (state) => {
    await act("worker-start", { spec: "Check" });
    fixture.follow.mockResolvedValue({ state, events: [] });
    const signal = new AbortController().signal;
    const [result] = (await threadRuns("parent", "thread", signal)).runs[0]!.results;
    expect(result?.state).toBe(state === "completed" ? "succeeded" : "stopped");
    await expect(
      threadRuns("parent", "thread", signal, { acknowledged: true, settlements: [result!] }),
    ).rejects.toThrow("result changed");
  },
);
