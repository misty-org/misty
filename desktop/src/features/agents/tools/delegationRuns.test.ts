import { beforeEach, expect, it, vi } from "vitest";
import { deferred } from "@/tests/mocks/deferred";

const run = vi.hoisted(() => ({
  created: [] as Record<string, unknown>[],
  follow: vi.fn(),
  canceled: [] as string[],
  begin: vi.fn(),
  resolve: vi.fn(),
  verify: vi.fn(),
}));

vi.mock("@tauri-apps/api/webview", () => ({ getCurrentWebview: () => ({ label: "main" }) }));
vi.mock("@tauri-apps/api/core", async () => {
  const { fakeInvoke } = await import("./run-state/fakeMistyDb.testSupport");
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
vi.mock("@shared/platform/tauri", () => import("@/tests/mocks/tauriHost"));
vi.mock("@features/agents/runs/invocations/api", () => ({
  aiSurfaceAPI: {
    createInvocation: async (input: Record<string, unknown>) => {
      await run.begin(input);
      run.created.push(input);
      return { invocationId: `child-${run.created.length}` };
    },
  },
}));
vi.mock("@features/agents/runs/invocations/invocationSubscription", () => ({
  readRunFollow: run.follow,
}));
vi.mock("@features/agents/runs/local-run/delegationTarget", () => ({
  resolveDelegationTarget: run.resolve,
  assertDelegationScope: run.verify,
}));

import { cancelSubAgentsOf, launchDelegation, stopWorker } from "./delegationRuns";
import { localDocuments } from "@features/agents/conversations/state/localChats";
import { childrenOf, delegationHash, saveChild, type Child, type Task } from "./delegationTools";
import { LocalToolRejected } from "./host";
import { rememberRun } from "./runContexts";
import type { AiInvocationRequest } from "@features/agents/runs/invocations/invocationRequest";

const start = (task: Task, { callId = "call", runId = "parent" } = {}) =>
  launchDelegation({ runId, callId, signal: new AbortController().signal }, task);

const stop = (taskId: string, parentId = "parent") =>
  stopWorker(parentId, taskId, new AbortController().signal);

const target = {
  owner: "me",
  spaceId: "team",
  parentRunId: "parent",
  mode: { kind: "asks", native: "on-request" },
  engine: "codex",
  model: "gpt-5",
};
const review = { goal: "Review", engine: "codex", model: "gpt-5", context: "private note" };

const child = (runId: string, extra: Partial<Child> = {}): Child => ({
  callId: runId,
  taskHash: "hash",
  goal: "test",
  runId,
  state: "running",
  answer: "",
  error: "",
  ...extra,
});

beforeEach(async () => {
  const { rows, settings } = await import("./run-state/fakeMistyDb.testSupport");
  rows.clear();
  settings.clear();
  run.created.length = 0;
  run.canceled.length = 0;
  run.follow.mockReset();
  run.begin.mockReset();
  run.verify.mockReset();
  run.resolve.mockReset().mockResolvedValue(target);
  await rememberRun(
    "parent",
    "chat",
    {
      agentId: "agent",
      spaceId: "team",
      permissionMode: "ask",
    } as AiInvocationRequest,
    { account: "me", engineId: "claude" },
  );
});

it("starts a local helper under its parent, and a retried call doesn't start it again", async () => {
  await start(review);
  expect(run.resolve).toHaveBeenCalledWith(
    expect.objectContaining({ spaceId: "team", agentId: "agent", engineId: "claude" }),
    review,
  );
  expect(run.created).toMatchObject([
    {
      trigger: "delegated",
      agentId: "agent",
      spaceId: "team",
      permissionMode: "ask",
      parentRunId: "parent",
      delegatedFrom: "parent",
      idempotencyKey: "delegate:parent:call",
      delegationTarget: { ...target, verify: expect.any(Function) },
    },
  ]);
  const prompt = String(run.created[0]!.prompt);
  expect(prompt).toContain("Goal: Review");
  expect(prompt).toContain("Context:\nprivate note");
  (
    run.created[0]!.delegationTarget as NonNullable<AiInvocationRequest["delegationTarget"]>
  ).verify();
  expect(run.verify).toHaveBeenLastCalledWith(target);
  const saved = await childrenOf("me", "parent");
  expect(saved).toMatchObject([{ runId: "child-1", engine: "codex", model: "gpt-5" }]);
  expect(JSON.stringify(saved)).not.toMatch(/on-request|team-window|private note/);
  await start(review);
  expect(run.resolve).toHaveBeenCalledOnce();
  expect(run.created).toHaveLength(1);
  await expect(start({ ...review, goal: "altered" })).rejects.toThrow("call changed");
});

it("starts one helper for concurrent retries while separate calls stay independent", async () => {
  await Promise.all([start(review), start(review), start(review, { callId: "other" })]);
  expect(run.created.map((row) => row.idempotencyKey).sort()).toEqual([
    "delegate:parent:call",
    "delegate:parent:other",
  ]);
  expect(await childrenOf("me", "parent")).toHaveLength(2);
});

it("starts nothing when the CLI is unavailable, or another one is resolved", async () => {
  run.resolve
    .mockRejectedValueOnce(new Error("disabled CLI"))
    .mockResolvedValueOnce({ ...target, engine: "claude" });
  await expect(start(review)).rejects.toThrow("disabled CLI");
  await expect(start(review)).rejects.toThrow("target is unavailable");
  expect(run.created).toEqual([]);
  expect(await childrenOf("me", "parent")).toEqual([]);
});

it("rechecks target scope before launching", async () => {
  run.verify.mockImplementation(() => {
    throw new Error("account changed");
  });
  await expect(start(review)).rejects.toThrow("account changed");
  expect(run.created).toHaveLength(0);
});

it("refuses an unknown run, a call with no id, and a helper that asks for its own", async () => {
  await expect(start(review, { runId: "ghost" })).rejects.toThrow(
    "no record of what this run may use",
  );
  await expect(start(review, { callId: "  " })).rejects.toThrow("The tool arguments are invalid.");
  await rememberRun("worker", "", { agentId: "agent" } as AiInvocationRequest, {
    account: "me",
    engineId: "claude",
    parentRunId: "parent",
  });
  await expect(start(review, { runId: "worker" })).rejects.toThrow("can't start helpers");
  expect(run.resolve).not.toHaveBeenCalled();
});

it.each([
  { goal: " " },
  { goal: "x".repeat(4001) },
  { goal: "a", engine: "codex --flag" },
  { goal: "a", model: "--unsafe" },
  { goal: "a", model: "x".repeat(201) },
  { goal: "a", engine: "codex", baseBranch: "main" },
])("refuses an assignment that can't start", async (task) => {
  await expect(start(task)).rejects.toBeInstanceOf(LocalToolRejected);
  expect(run.resolve).not.toHaveBeenCalled();
  expect(run.created).toHaveLength(0);
});

it("cancels a launched helper if it can't be saved", async () => {
  const swap = vi.spyOn(localDocuments, "swap").mockResolvedValue(false);
  try {
    await expect(start(review)).rejects.toThrow("Another window");
    expect(run.canceled).toEqual(["child-1"]);
    expect(await childrenOf("me", "parent")).toEqual([]);
  } finally {
    swap.mockRestore();
  }
});

it("does not cancel a helper after losing only the acknowledgement", async () => {
  const original = localDocuments.swap;
  const swap = vi.spyOn(localDocuments, "swap").mockImplementationOnce(async (...args) => {
    await original(...args);
    throw new Error("response lost");
  });
  try {
    await start(review);
    expect(run.canceled).toEqual([]);
    expect(await childrenOf("me", "parent")).toHaveLength(1);
  } finally {
    swap.mockRestore();
  }
});

it("stops a helper if its parent ends before launch has returned", async () => {
  const launching = deferred<void>();
  run.begin.mockReturnValueOnce(launching.promise);
  const pending = start(review);
  await vi.waitFor(() => expect(run.begin).toHaveBeenCalledTimes(1));
  await cancelSubAgentsOf("parent");
  expect(run.canceled).toEqual([]);
  launching.resolve();
  await expect(pending).rejects.toMatchObject({ name: "AbortError" });
  expect(run.canceled).toEqual(["child-1"]);
  expect(await childrenOf("me", "parent")).toMatchObject([{ runId: "child-1" }]);
});

async function workerFixture(parentRunId = "parent", spaceId = "team", account = "me") {
  await rememberRun(
    "worker",
    "",
    { agentId: "agent", spaceId } as AiInvocationRequest,
    { account, parentRunId },
  );
  await saveChild("me", "parent", child("worker"));
  await saveChild("me", "parent", child("sibling"));
}

it("stops a run's unfinished helpers, but none when it completed or belongs to another", async () => {
  await workerFixture();
  await saveChild("me", "parent", child("done", { state: "completed" }));
  await cancelSubAgentsOf("parent", true);
  await cancelSubAgentsOf("ghost");
  expect(run.canceled).toEqual([]);
  await cancelSubAgentsOf("parent");
  expect(run.canceled).toEqual(["worker", "sibling"]);
  run.canceled.length = 0;
  await workerFixture("parent", "elsewhere");
  await cancelSubAgentsOf("parent");
  expect(run.canceled).toEqual(["sibling"]);
});

it("stops only the requested live task, persists the acknowledged terminal state and never reissues it", async () => {
  await workerFixture();
  run.follow
    .mockResolvedValueOnce({ state: "running", events: [] })
    .mockResolvedValueOnce({ state: "running", events: [] })
    .mockResolvedValue({ state: "canceled", events: [] });
  const expected = { taskId: "worker", state: "canceled", outcome: "stopped" };
  await expect(stop("worker")).resolves.toMatchObject(expected);
  await expect(stop("worker")).resolves.toMatchObject(expected);
  expect(run.canceled).toEqual(["worker"]);
  expect((await childrenOf("me", "parent")).map((row) => row.state)).toEqual([
    "canceled",
    "running",
  ]);
});

it.each([
  ["foreign", "team", "me"],
  ["parent", "other", "me"],
  ["parent", "team", "other"],
])("rejects a foreign dispatch %s %s %s", async (parent, space, account) => {
  await workerFixture(parent, space, account);
  await expect(stop("worker")).rejects.toThrow("no longer available");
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
  await expect(stop("worker")).rejects.toThrow("scope changed");
  expect(run.canceled).toEqual([]);
});

it("refuses a forged parent, missing worker and failed status read", async () => {
  await workerFixture();
  for (const taskId of ["foreign", "parent", ""])
    await expect(stop(taskId)).rejects.toThrow("no longer available");
  await expect(stop("worker", "forged")).rejects.toThrow("no longer available");
  run.follow
    .mockRejectedValueOnce(new Error("offline"))
    .mockResolvedValueOnce({ state: "missing", events: [] });
  await expect(stop("worker")).rejects.toThrow("offline");
  await expect(stop("worker")).rejects.toThrow();
  expect(run.canceled).toEqual([]);
});

it("keeps the complete answer of a worker that ended before it could be stopped", async () => {
  await workerFixture();
  const answer = "full answer ".repeat(60);
  run.follow.mockResolvedValue({
    state: "completed",
    events: [{ type: "assistant.message", text: answer }],
  });
  const ended = { taskId: "worker", outcome: "settled", state: "completed", answer };
  await expect(stop("worker")).resolves.toMatchObject(ended);
  await expect(stop("worker")).resolves.toMatchObject(ended);
  expect(run.canceled).toEqual([]);
  expect(run.follow).toHaveBeenCalledOnce();
});

it("does not cancel after the requesting parent exits during approval", async () => {
  await workerFixture();
  run.follow
    .mockResolvedValueOnce({ state: "running", events: [] })
    .mockResolvedValueOnce({ state: "completed", events: [] });
  await expect(stop("worker")).rejects.toThrow();
  expect(run.canceled).toEqual([]);
});

it("tells assignments apart by where they run", async () => {
  const task = { goal: "Review", engine: "codex", worktree: "new-top-level" as const };
  const hash = (extra: Partial<Task>) => delegationHash("team", { ...task, ...extra });
  const hashes = await Promise.all([
    hash({}),
    hash({ baseBranch: "main" }),
    hash({ baseBranch: "release" }),
    hash({ baseBranch: "main", repo: "github.com/owner/a" }),
    hash({ baseBranch: "main", repo: "github.com/owner/b" }),
  ]);
  expect(new Set(hashes).size).toBe(5);
});

it("merges concurrent saves without losing siblings, and keeps settled results", async () => {
  const { rows, beforeSwap } = await import("./run-state/fakeMistyDb.testSupport");
  const first = child("one");
  const second = child("two");
  beforeSwap.hook = () => {
    rows.set("me/run/delegation:parent", JSON.stringify({ children: [second] }));
  };
  expect(await saveChild("me", "parent", first)).toEqual([second, first]);
  const settled = { ...first, state: "completed", answer: "done" };
  const failed = { ...second, state: "failed", error: "bad" };
  await Promise.all([saveChild("me", "parent", settled), saveChild("me", "parent", failed)]);
  await saveChild("me", "parent", second);
  await saveChild("me", "parent", first);
  expect(await childrenOf("me", "parent")).toEqual([failed, settled]);
  await expect(saveChild("me", "parent", { ...first, runId: "other" })).rejects.toThrow(
    "already started",
  );
});
