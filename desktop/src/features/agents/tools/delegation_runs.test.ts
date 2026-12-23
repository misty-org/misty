import { beforeEach, expect, it, vi } from "vitest";
import { deferred } from "@/tests/deferred";
import type * as RunContextsModule from "./run_contexts";

const run = vi.hoisted(() => ({
  created: [] as Record<string, unknown>[],
  follow: vi.fn(),
  canceled: [] as string[],
  followers: new Map<string, (event: { type: string }) => void>(),
  settle: vi.fn(),
  tabs: vi.fn(),
  begin: vi.fn(),
  resolve: vi.fn(),
  verify: vi.fn(),
  publish: vi.fn(),
}));

vi.mock("@tauri-apps/api/core", async () => {
  const { fakeInvoke } = await import("./run-state/fake_misty_db.test_support");
  return {
    invoke: async (command: string, args: Record<string, string | null>) => {
      if (command === "agent_run_cancel") {
        run.canceled.push(String(args.runId));
        return undefined;
      }
      return fakeInvoke(command, args);
    },
  };
});
vi.mock("@/shared/platform/tauri", () => import("@/tests/mocks/tauri_host"));
vi.mock("@/features/agents/runs/invocations/api", () => ({
  aiSurfaceAPI: {
    createInvocation: async (input: Record<string, unknown>) => {
      await run.begin(input);
      run.created.push(input);
      return { invocationId: `child-${run.created.length}` };
    },
  },
}));
vi.mock("@/features/agents/runs/invocations/invocation_subscription", () => ({
  readRunFollow: run.follow,
}));
vi.mock("@/features/agents/runs/local-run/local_run_events", () => ({
  followLocalRunEvents: (runId: string, listener: (event: { type: string }) => void) => {
    run.followers.set(runId, listener);
    return () => run.followers.delete(runId);
  },
  publishLocalRunEvent: run.publish,
}));
vi.mock("@/features/agents/runs/local-run/delegation_target", () => ({
  resolveDelegationTargets: run.resolve,
  assertDelegationScope: run.verify,
}));
vi.mock("./device_job", () => ({
  buildDeviceJob: (input: unknown) => input,
  settleDeviceJob: run.settle,
  deviceJobMs: 1000,
}));
vi.mock("./run_contexts", async (load) => ({
  ...(await load<typeof RunContextsModule>()),
  openedTabs: run.tabs,
}));

import { cancelSubAgentsOf, delegatedWorker, delegationTools } from "./delegation_runs";
import { localDocuments } from "@/features/agents/conversations/state/local_chats";
import { childrenOf, delegationHash, saveChildren } from "./delegation_tools";
import { rememberRun } from "./run_contexts";
import type { AiInvocationRequest } from "@/features/agents/runs/invocations/invocation_request";

const call = (
  name: string,
  input: Record<string, unknown>,
  { callId = "call", runId = "parent", signal = new AbortController().signal } = {},
) => delegationTools[name]!({ runId, callId, name, input, signal });

const tabScope = {
  deviceId: "device-1",
  kind: "browser_tab" as const,
  opaqueRef: "scope-ref",
  capabilities: ["browser.spawn_tabs"],
  metadata: { task_id: "task-9" },
};

beforeEach(async () => {
  const { rows, settings } = await import("./run-state/fake_misty_db.test_support");
  rows.clear();
  settings.clear();
  run.created.length = 0;
  run.canceled.length = 0;
  run.followers.clear();
  run.follow.mockReset();
  run.settle.mockReset();
  run.tabs.mockReset();
  run.begin.mockReset();
  run.verify.mockReset();
  run.resolve.mockReset();
  run.publish.mockReset();
  await rememberRun("parent", "chat", { agentId: "agent" } as AiInvocationRequest, [tabScope], {
    account: "me",
  });
});

const target = {
  owner: "me",
  spaceId: "team",
  parentRunId: "parent",
  mode: { kind: "ask", native: "on-request" },
  engine: "codex",
  model: "gpt-5",
};

it("verifies the whole batch before opening tabs, starts local targets under the same parent, and reports task IDs", async () => {
  await rememberRun(
    "parent",
    "chat",
    {
      agentId: "agent",
      spaceId: "team",
      windowLabel: "team-window",
      permissionMode: "ask",
    } as AiInvocationRequest,
    [tabScope],
    { account: "me", engineId: "claude" },
  );
  const tasks = [
    { goal: "Review", engine: "codex", model: "gpt-5" },
    { goal: "Compare", model: "sonnet" },
    { goal: "Verify" },
  ];
  const second = { ...target, engine: "claude", model: "sonnet" };
  run.resolve.mockResolvedValue([target, second, undefined]);
  run.settle.mockResolvedValue({ ok: true, output: { tabs: ["t1", "t2", "t3"] } });
  run.tabs.mockReturnValue([
    { opaqueRef: "tab-1" },
    { opaqueRef: "tab-2" },
    { opaqueRef: "tab-3" },
  ]);
  run.follow.mockResolvedValue({ state: "completed", events: [] });
  const result = await call("agent.delegate", { tasks });
  expect(run.resolve).toHaveBeenCalledWith(
    expect.objectContaining({
      spaceId: "team",
      agentId: "agent",
      engineId: "claude",
    }),
    tasks,
  );
  expect(run.resolve.mock.invocationCallOrder[0]!).toBeLessThan(
    run.settle.mock.invocationCallOrder[0]!,
  );
  expect(run.created[0]).toMatchObject({
    agentId: "agent",
    spaceId: "team",
    permissionMode: "ask",
    parentRunId: "parent",
    delegationTarget: { ...target, verify: expect.any(Function) },
  });
  expect(run.created[1]).toMatchObject({ spaceId: "team", delegationTarget: second });
  expect(run.created[2]?.delegationTarget).toBeUndefined();
  expect(run.created[2]?.spaceId).toBe("team");
  (
    run.created[0]!.delegationTarget as NonNullable<AiInvocationRequest["delegationTarget"]>
  ).verify();
  expect(run.verify).toHaveBeenLastCalledWith(target);
  const children = [
    { taskId: "child-1", engine: "codex", model: "gpt-5" },
    { taskId: "child-2", engine: "claude", model: "sonnet" },
    { taskId: "child-3" },
  ];
  expect(result).toMatchObject({ subagents: children });
  expect(run.publish).toHaveBeenLastCalledWith(
    "parent",
    expect.objectContaining({
      delegation: { children: children.map((child) => expect.objectContaining(child)) },
    }),
  );
  expect(JSON.stringify(await childrenOf("me", "parent"))).not.toMatch(
    /on-request|tab-1|team-window/,
  );
  await call("agent.delegate", { tasks });
  expect(run.resolve).toHaveBeenCalledTimes(1);
  expect(run.created).toHaveLength(3);
  expect(run.settle).toHaveBeenCalledTimes(1);
});

it("never opens tabs or starts the first task when a later CLI is unavailable or unresolved", async () => {
  const tasks = [{ goal: "legacy" }, { goal: "needs CLI", engine: "codex" }];
  run.resolve
    .mockRejectedValueOnce(new Error("disabled CLI"))
    .mockResolvedValueOnce([undefined, undefined]);
  await expect(call("agent.delegate", { tasks })).rejects.toThrow("disabled CLI");
  await expect(call("agent.delegate", { tasks })).rejects.toThrow("target is unavailable");
  expect(run.settle).not.toHaveBeenCalled();
  expect(run.created).toEqual([]);
  expect(await childrenOf("me", "parent")).toEqual([]);
});

it("rechecks target scope after tab creation and before launching", async () => {
  run.resolve.mockResolvedValue([{ ...target, spaceId: "" }]);
  run.settle.mockResolvedValue({ ok: true, output: { tabs: ["t"] } });
  run.tabs.mockReturnValue([{ opaqueRef: "t" }]);
  run.verify.mockImplementation(() => {
    throw new Error("account changed");
  });
  await expect(
    call("agent.delegate", { tasks: [{ goal: "work", engine: "codex" }] }),
  ).rejects.toThrow("account changed");
  expect(run.created).toHaveLength(0);
});

it("opens a browser tab for each sub-agent and hands each its own", async () => {
  run.settle.mockResolvedValue({ ok: true, output: { tabs: ["t1", "t2"] } });
  run.tabs.mockReturnValue([{ opaqueRef: "tab-1" }, { opaqueRef: "tab-2" }]);
  run.follow.mockResolvedValue({ state: "completed", events: [] });
  await call("agent.delegate", { tasks: [{ goal: "Look up one" }, { goal: "Look up two" }] });
  expect(run.settle.mock.calls[0]![0]).toMatchObject({
    operation: "browser.spawn_tabs",
    config: { agentId: "agent", taskId: "task-9" },
    input: { count: 2, scopeId: "scope-ref" },
  });
  expect(run.created.map((item) => item.deviceContexts)).toEqual([
    [{ opaqueRef: "tab-1" }],
    [{ opaqueRef: "tab-2" }],
  ]);
});

it("says so when the tabs couldn't be opened", async () => {
  run.settle.mockResolvedValue({ ok: false });
  await expect(call("agent.delegate", { tasks: [{ goal: "Look" }] })).rejects.toThrow(
    "could not open browser tabs",
  );
  expect(run.created).toHaveLength(0);
});

it("runs without tabs when this run has no browser to open them in", async () => {
  await rememberRun("solo", "chat", { agentId: "agent" } as AiInvocationRequest, [], {
    account: "me",
  });
  run.follow.mockResolvedValue({ state: "completed", events: [] });
  await call("agent.delegate", { tasks: [{ goal: "Look" }] }, { runId: "solo" });
  expect(run.settle).not.toHaveBeenCalled();
  expect(run.created[0]).toMatchObject({ deviceContexts: [] });
});

it("refuses an unknown run and a call with no id", async () => {
  await expect(
    call("agent.delegate", { tasks: [{ goal: "a" }] }, { runId: "ghost" }),
  ).rejects.toThrow("no record of what this run may use");
  await expect(
    call("agent.delegate", { tasks: [{ goal: "a" }], browser: false }, { callId: "  " }),
  ).rejects.toThrow("The tool arguments are invalid.");
});

it("waits for a child to finish, then reports its answer or its error", async () => {
  let state = "running";
  run.follow.mockImplementation(async (runId: string) =>
    runId === "child-1"
      ? {
          state,
          events:
            state === "running"
              ? []
              : [
                  { type: "assistant.message", text: "not json" },
                  { type: "invocation.failed", error: "Blocked" },
                ],
        }
      : null,
  );
  const first = new AbortController();
  const pending = call(
    "agent.delegate",
    {
      tasks: [{ goal: "Find", output_schema: { type: "object" } }, { goal: "Other" }],
      browser: false,
    },
    { signal: first.signal },
  );
  await vi.waitFor(() => expect(run.followers.has("child-1")).toBe(true));
  state = "failed";
  run.followers.get("child-2")?.({ type: "message.delta" });
  run.followers.get("child-1")!({ type: "invocation.failed" });
  await vi.waitFor(() => expect(run.followers.has("child-1")).toBe(false));
  const controller = new AbortController();
  controller.abort();
  const result = (await call("agent.wait", {}, { signal: controller.signal })) as {
    subagents: Record<string, unknown>[];
    still_running: number;
    next?: string;
  };
  expect(result.subagents[0]).toMatchObject({
    state: "failed",
    answer: "not json",
    error: "Blocked",
  });
  expect(result.still_running).toBe(1);
  expect(result.next).toContain("agent_wait");
  first.abort();
  expect(await pending).toMatchObject({ still_running: 1 });
});

it("stops a run's unfinished sub-agents, and nothing for a run it doesn't know", async () => {
  await saveChildren("me", "parent", [
    { callId: "c", taskIndex: 0, goal: "a", runId: "r1", state: "running", answer: "", error: "" },
    {
      callId: "c",
      taskIndex: 1,
      goal: "b",
      runId: "r2",
      state: "completed",
      answer: "",
      error: "",
    },
  ]);
  await cancelSubAgentsOf("parent");
  expect(run.canceled).toEqual(["r1"]);
  await cancelSubAgentsOf("ghost");
  expect(run.canceled).toEqual(["r1"]);
  expect(await childrenOf("me", "parent")).toHaveLength(2);
});

it("reads only a known child for immediate status, rejecting tasks outside this parent's ledger", async () => {
  const base = { callId: "work", goal: "test", state: "running", answer: "", error: "" };
  await saveChildren("me", "parent", [
    { ...base, runId: "child-a", taskIndex: 0 },
    { ...base, runId: "child-b", taskIndex: 1, engine: "codex", model: "gpt-5" },
  ]);
  await saveChildren("me", "different-parent", [{ ...base, runId: "foreign", taskIndex: 0 }]);
  await saveChildren("other-owner", "parent", [{ ...base, runId: "elsewhere", taskIndex: 0 }]);
  for (const taskId of ["foreign", "elsewhere", "parent", "missing", "", null, 2]) {
    await expect(call("agent.wait", { taskId })).rejects.toThrow("No such sub-agent");
  }
  expect(run.follow).not.toHaveBeenCalled();
  run.follow.mockResolvedValueOnce({ state: "running", events: [] }).mockResolvedValueOnce({
    state: "completed",
    events: [{ type: "assistant.message", text: "Finished" }],
  });
  const status = { taskId: "child-b" };
  await expect(call("agent.wait", status)).resolves.toMatchObject({
    still_running: 1,
    subagents: [{ task: 2, taskId: "child-b", state: "running", engine: "codex", model: "gpt-5" }],
  });
  expect(run.followers.size).toBe(0);
  await expect(call("agent.wait", status)).resolves.toMatchObject({
    still_running: 0,
    subagents: [{ taskId: "child-b", answer: "Finished" }],
  });
  await call("agent.wait", status);
  expect(run.follow.mock.calls).toEqual([["child-b"], ["child-b"]]);
  expect(await childrenOf("me", "parent")).toMatchObject([
    { runId: "child-a", state: "running" },
    { runId: "child-b", state: "completed" },
  ]);
});

it("records each launch before the next, then replays just the missing slots after partial failure", async () => {
  const batch = {
    tasks: [{ goal: "first", context: "private note" }, { goal: "second" }, { goal: "third" }],
  };
  run.settle.mockResolvedValue({ ok: true, output: { tabs: [] } });
  run.tabs
    .mockReturnValueOnce([{ opaqueRef: "one" }, { opaqueRef: "two" }, { opaqueRef: "three" }])
    .mockReturnValueOnce([{ opaqueRef: "next-two" }, { opaqueRef: "next-three" }]);
  run.begin.mockResolvedValueOnce(undefined).mockImplementationOnce(async () => {
    expect(await childrenOf("me", "parent")).toMatchObject([{ taskIndex: 0, runId: "child-1" }]);
    throw new Error("could not launch");
  });
  await expect(call("agent.delegate", batch)).rejects.toThrow("could not launch");
  expect(run.publish).toHaveBeenCalledWith(
    "parent",
    expect.objectContaining({
      delegation: {
        children: [expect.objectContaining({ invocationId: "child-1", state: "running" })],
      },
    }),
  );
  expect(JSON.stringify(await childrenOf("me", "parent"))).not.toContain("private note");
  await expect(
    call("agent.delegate", { tasks: [batch.tasks[0], { goal: "altered" }, batch.tasks[2]] }),
  ).rejects.toThrow("call changed");
  run.follow.mockResolvedValue({ state: "completed", events: [] });
  await expect(call("agent.delegate", batch)).resolves.toMatchObject({ still_running: 0 });
  expect(run.settle.mock.calls[1]![0].input).toMatchObject({
    count: 2,
    labels: ["second", "third"],
  });
  expect(run.created.map((row) => row.idempotencyKey)).toEqual([
    "delegate:parent:call:0",
    "delegate:parent:call:1",
    "delegate:parent:call:2",
  ]);
  expect(run.created[1]?.deviceContexts).toEqual([{ opaqueRef: "next-two" }]);
  expect(await childrenOf("me", "parent")).toHaveLength(3);
  expect(run.canceled).toEqual([]);
});

it("cancels a launched child if its ledger is unavailable and stops before the next task", async () => {
  const swap = vi.spyOn(localDocuments, "swap").mockResolvedValue(false);
  try {
    await expect(
      call("agent.delegate", { tasks: [{ goal: "A" }, { goal: "B" }], browser: false }),
    ).rejects.toThrow("Another window");
    expect(run.canceled).toEqual(["child-1"]);
    expect(run.created).toHaveLength(1);
    expect(await childrenOf("me", "parent")).toEqual([]);
  } finally {
    swap.mockRestore();
  }
});

it("does not cancel a child after losing only the acknowledgement", async () => {
  const original = localDocuments.swap;
  const swap = vi.spyOn(localDocuments, "swap").mockImplementationOnce(async (...args) => {
    await original(...args);
    throw new Error("response lost");
  });
  try {
    run.follow.mockResolvedValue({ state: "completed", events: [] });
    await call("agent.delegate", { tasks: [{ goal: "A" }], browser: false });
    expect(run.canceled).toEqual([]);
    expect(await childrenOf("me", "parent")).toHaveLength(1);
  } finally {
    swap.mockRestore();
  }
});

it("stops a child if its parent ends before launch has returned and never starts the next", async () => {
  const launching = deferred<void>();
  run.begin.mockReturnValueOnce(launching.promise);
  const pending = call("agent.delegate", {
    tasks: [{ goal: "first" }, { goal: "next" }],
    browser: false,
  });
  await vi.waitFor(() => expect(run.begin).toHaveBeenCalledTimes(1));
  await cancelSubAgentsOf("parent", "me");
  expect(run.canceled).toEqual([]);
  launching.resolve();
  await expect(pending).rejects.toMatchObject({ name: "AbortError" });
  expect(run.canceled).toEqual(["child-1"]);
  expect(run.created).toHaveLength(1);
  expect(await childrenOf("me", "parent")).toMatchObject([{ runId: "child-1" }]);
});

async function workerFixture(parentRunId = "parent", spaceId = "", account = "me") {
  await rememberRun(
    "worker",
    "",
    { agentId: "agent", spaceId, windowLabel: "worker-window" } as AiInvocationRequest,
    [],
    {
      account,
      parentRunId,
    },
  );
  const base = { callId: "delegate", goal: "test", state: "running", answer: "", error: "" };
  await saveChildren("me", "parent", [
    { ...base, taskIndex: 0, runId: "worker" },
    { ...base, taskIndex: 1, runId: "sibling" },
  ]);
}

it("stops only the requested live task, persists the acknowledged terminal state and never reissues it", async () => {
  await workerFixture();
  run.follow
    .mockResolvedValueOnce({ state: "running", events: [] })
    .mockResolvedValueOnce({ state: "running", events: [] })
    .mockResolvedValue({ state: "canceled", events: [] });
  const expected = { taskId: "worker", state: "canceled", outcome: "stopped" };
  await expect(call("agent.stop", { taskId: "worker" })).resolves.toEqual(expected);
  await expect(call("agent.stop", { taskId: "worker" })).resolves.toEqual(expected);
  expect(run.canceled).toEqual(["worker"]);
  expect((await childrenOf("me", "parent")).map((row) => row.state)).toEqual([
    "canceled",
    "running",
  ]);
});

it.each([
  ["foreign", "", "me"],
  ["parent", "other", "me"],
  ["parent", "", "other"],
])("rejects a foreign dispatch %s %s %s", async (parent, space, account) => {
  await workerFixture(parent, space, account);
  await expect(call("agent.stop", { taskId: "worker" })).rejects.toThrow();
  expect(run.canceled).toEqual([]);
  expect(run.follow).not.toHaveBeenCalled();
});

it("does not stop on an ownership change between confirmation and live status", async () => {
  await workerFixture();
  run.follow.mockImplementationOnce(async () => {
    run.verify.mockImplementation(() => {
      throw new Error("scope changed");
    });
    return { state: "running", events: [] };
  });
  await expect(call("agent.stop", { taskId: "worker" })).rejects.toThrow("scope changed");
  expect(run.canceled).toEqual([]);
});

it("refuses a forged parent, stale chat, missing worker and failed status read", async () => {
  await workerFixture();
  await expect(call("agent.stop", { taskId: "worker", parentId: "parent" })).rejects.toThrow();
  await expect(
    delegatedWorker("parent", "worker", { conversationId: "other", stop: true }),
  ).rejects.toThrow();
  run.follow
    .mockRejectedValueOnce(new Error("offline"))
    .mockResolvedValueOnce({ state: "missing", events: [] });
  await expect(call("agent.stop", { taskId: "worker" })).rejects.toThrow("offline");
  await expect(call("agent.stop", { taskId: "worker" })).rejects.toThrow();
  expect(run.canceled).toEqual([]);
});

it("preserves the complete settled answer but returns only status to the stop caller", async () => {
  await workerFixture();
  const answer = "full answer ".repeat(60);
  run.follow.mockResolvedValue({
    state: "completed",
    events: [{ type: "assistant.message", text: answer }],
  });
  await expect(call("agent.stop", { taskId: "worker" })).resolves.toEqual({
    taskId: "worker",
    outcome: "settled",
    state: "completed",
  });
  expect(run.canceled).toEqual([]);
  await expect(
    delegatedWorker("parent", "worker", { conversationId: "chat" }),
  ).resolves.toMatchObject({ answer });
});

it("does not cancel after the requesting parent exits during approval", async () => {
  await workerFixture();
  run.follow
    .mockResolvedValueOnce({ state: "running", events: [] })
    .mockResolvedValueOnce({ state: "completed", events: [] });
  await expect(call("agent.stop", { taskId: "worker" })).rejects.toThrow();
  expect(run.canceled).toEqual([]);
});

async function lineage(depth: number) {
  for (let i = 0; i <= depth; ++i) {
    const parentRunId = i ? "w" + (i - 1) : undefined;
    const runId = "w" + i;
    await rememberRun(
      runId,
      "chat",
      {
        agentId: "agent",
        spaceId: "team",
        windowLabel: "here",
        permissionMode: "ask",
        collaborationMode: "act",
      } as AiInvocationRequest,
      [],
      { account: "me", engineId: "claude", parentRunId },
    );
    if (parentRunId)
      await saveChildren("me", parentRunId, [
        {
          callId: "edge",
          taskIndex: 0,
          runId,
          goal: "compare",
          answer: "",
          error: "",
          state: "running",
          batchHash: "valid",
          engine: "claude",
        },
      ]);
  }
}
const nested = (
  runId: string,
  nestedParent?: string,
  input: Record<string, unknown> = { browser: false, tasks: [{ goal: "compare" }] },
) =>
  delegationTools["agent.delegate"]!({
    name: "agent.delegate",
    runId,
    callId: "nested",
    input,
    nestedParent,
    signal: new AbortController().signal,
  });

it("keeps old batch identities and binds new ones to both placement selectors", async () => {
  const task = { goal: "Review", engine: "codex", worktree: "new-top-level" as const };
  const hash = (baseBranch?: string, repo?: string) =>
    delegationHash("team", false, [{ ...task, baseBranch, repo }]);
  const legacy = await delegationHash("team", false, [task]);
  expect(legacy).toBe("c26df65293ad14360bc07e2178d30ae665425502477aabda863e3ad9c2e737a9");
  expect(await hash()).toBe(legacy);
  expect(
    new Set([
      legacy,
      await hash("main"),
      await hash("release"),
      await hash("main", "github.com/owner/a"),
      await hash("main", "github.com/owner/b"),
    ]).size,
  ).toBe(5);
});

it("refuses repository or branch overrides from a plain or nested delegate", async () => {
  const task = { goal: "Review", engine: "codex", worktree: "new-top-level", baseBranch: "main" };
  await lineage(1);
  for (const selectors of [task, { ...task, repo: "github.com/owner/repo" }]) {
    const input = { browser: false, tasks: [selectors] };
    await expect(call("agent.delegate", input)).rejects.toThrow("detached");
    await expect(nested("w1", "w0", input)).rejects.toThrow("detached");
  }
  await expect(
    call("agent.delegate", { browser: false, tasks: [{ goal: "Review" }], baseBranch: "main" }),
  ).rejects.toThrow("detached");
  expect(run.resolve).not.toHaveBeenCalled();
  expect(run.created).toHaveLength(0);
});

it("allows an approved fourth level local worker on another engine and no fifth level", async () => {
  await lineage(4);
  await expect(nested("w4", "w3")).rejects.toThrow("depth 5");
  run.resolve.mockResolvedValue([{ ...target, parentRunId: "w3" }]);
  run.follow.mockResolvedValue({ state: "completed", events: [] });
  await nested("w3", "w2", { browser: false, tasks: [{ goal: "review", engine: "codex" }] });
  expect(run.created).toMatchObject([
    {
      parentRunId: "w3",
      delegatedFrom: "w3",
      deviceContexts: [],
      delegationTarget: { engine: "codex", parentRunId: "w3" },
    },
  ]);
  expect(run.resolve).toHaveBeenCalledOnce();
  expect(run.created).toHaveLength(1);
});

it("requires trusted approval, explicit browser false and no new checkout for nested workers", async () => {
  await lineage(1);
  const tasks = [{ goal: "review" }];
  await expect(
    nested("w1", undefined, { tasks, browser: false, nestedParent: "w0" }),
  ).rejects.toThrow("approval");
  await expect(nested("w1", "other")).rejects.toThrow("approval");
  await expect(nested("w1", "w0", { tasks })).rejects.toThrow("browser false");
  await expect(
    nested("w1", "w0", {
      browser: false,
      tasks: [{ goal: "review", engine: "codex", worktree: "new-child" }],
    }),
  ).rejects.toThrow("same workspace");
  expect(run.resolve).not.toHaveBeenCalled();
  expect(run.settle).not.toHaveBeenCalled();
  expect(run.created).toHaveLength(0);
});

it("rechecks every assignment after local CLI resolution even for an inherited target", async () => {
  await lineage(2);
  run.resolve.mockImplementation(async () => {
    const [edge] = await childrenOf("me", "w0");
    await saveChildren("me", "w0", [{ ...edge!, state: "completed" }]);
    return [{ ...target, parentRunId: "w2", engine: "claude" }];
  });
  await expect(nested("w2", "w1")).rejects.toThrow("verified local assignment");
  expect(run.resolve).toHaveBeenCalledWith(expect.objectContaining({ runId: "w2" }), [
    { goal: "compare", engine: "claude" },
  ]);
  expect(run.created).toHaveLength(0);
});

it("refuses cyclic and cross-Space ancestry and never cancels foreign descendants", async () => {
  await lineage(2);
  await rememberRun(
    "w1",
    "chat",
    { agentId: "agent", spaceId: "team", windowLabel: "here" } as AiInvocationRequest,
    [],
    { account: "me", engineId: "claude", parentRunId: "w2" },
  );
  await expect(nested("w2", "w1")).rejects.toThrow("verified local assignment");
  await lineage(2);
  await rememberRun(
    "w2",
    "chat",
    { agentId: "agent", spaceId: "elsewhere", windowLabel: "here" } as AiInvocationRequest,
    [],
    { account: "me", engineId: "claude", parentRunId: "w1" },
  );
  await expect(nested("w2", "w1")).rejects.toThrow("verified local assignment");
  await cancelSubAgentsOf("w0");
  expect(run.canceled).toEqual(["w1"]);
  expect(run.resolve).not.toHaveBeenCalled();
});

it("never raises the root's limit when a descendant has a higher setting", async () => {
  await lineage(2);
  await rememberRun(
    "w0",
    "chat",
    {
      agentId: "agent",
      spaceId: "team",
      windowLabel: "here",
      permissionMode: "ask",
      collaborationMode: "act",
    } as AiInvocationRequest,
    [],
    { account: "me", engineId: "claude", nestedWorkerMaxDepth: 2 },
  );
  await expect(nested("w2", "w1")).rejects.toThrow("at most 2 levels");
  expect(run.resolve).not.toHaveBeenCalled();
  expect(run.created).toHaveLength(0);
});

it("stops all verified descendants across four levels", async () => {
  await lineage(4);
  await cancelSubAgentsOf("w0");
  expect(run.canceled).toEqual(["w1", "w2", "w3", "w4"]);
});
