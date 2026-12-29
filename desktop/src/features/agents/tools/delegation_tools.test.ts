import { beforeEach, expect, it, vi } from "vitest";

vi.mock("@tauri-apps/api/core", async () => {
  const { fakeInvoke } = await import("./run-state/fake_misty_db.test_support");
  return { invoke: fakeInvoke };
});
vi.mock("@/shared/platform/tauri", () => import("@/tests/mocks/tauri_host"));
const run = vi.hoisted(() => ({
  created: [] as Record<string, unknown>[],
  follow: vi.fn(),
  published: [] as { type: string; delegation?: { children: unknown[] } }[],
}));
vi.mock("@/features/agents/runs/invocations/api", () => ({
  aiSurfaceAPI: {
    createInvocation: async (input: Record<string, unknown>) => {
      run.created.push(input);
      return { invocationId: `child-${run.created.length}` };
    },
  },
}));
vi.mock("@/features/agents/runs/invocations/invocation_subscription", () => ({
  readRunFollow: run.follow,
}));
vi.mock("@/features/agents/runs/local-run/local_run_events", () => ({
  followLocalRunEvents: () => () => undefined,
  publishLocalRunEvent: (_run: string, event: (typeof run.published)[number]) =>
    run.published.push(event),
}));
vi.mock("./device_job", () => ({
  buildDeviceJob: () => ({}),
  settleDeviceJob: async () => ({ ok: false }),
  deviceJobMs: 1000,
}));

import { delegatedPrompt, launchDelegation } from "./delegation_tools";
import { LocalToolRejected } from "./host";
import { rememberRun } from "./run_contexts";
import type { AiInvocationRequest } from "@/features/agents/runs/invocations/invocation_request";

const start = (input: Record<string, unknown>, callId = "call") =>
  launchDelegation({
    runId: "parent",
    callId,
    name: "agent.orchestration",
    input,
    signal: new AbortController().signal,
  });

beforeEach(async () => {
  const { rows, settings } = await import("./run-state/fake_misty_db.test_support");
  rows.clear();
  settings.clear();
  run.created.length = 0;
  run.published.length = 0;
  run.follow.mockReset();
  await rememberRun(
    "parent",
    "chat",
    { agentId: "agent", permissionMode: "auto" } as AiInvocationRequest,
    [],
    { account: "me" },
  );
});

it("gives a sub-agent everything it knows, and no way to ask anyone", () => {
  const prompt = delegatedPrompt({ goal: " Find it ", context: "Facts" });
  expect(prompt).toContain("there is no one to ask");
  expect(prompt).toContain("Goal: Find it");
  expect(prompt).toContain("Context:\nFacts");
  expect(prompt).toContain("End with a concise answer");
});

it("refuses tasks it can't start", async () => {
  await expect(start({ tasks: [] })).rejects.toBeInstanceOf(LocalToolRejected);
  await expect(
    start({ tasks: [{ goal: "a" }, { goal: "b" }, { goal: "c" }, { goal: "d" }] }),
  ).rejects.toThrow("give 1–3 tasks");
  await expect(start({ tasks: [{ goal: "a", output_schema: { type: "array" } }] })).rejects.toThrow(
    "type object",
  );
});

it("starts children under the parent and shows them", async () => {
  await start({
    tasks: [{ goal: "France", output_schema: { type: "object" } }, { goal: "Japan" }],
    browser: false,
  });
  expect(run.created).toHaveLength(2);
  expect(run.created[0]).toMatchObject({
    trigger: "delegated",
    delegatedFrom: "parent",
    parentRunId: "parent",
    notebookKey: "conversation:chat",
    agentId: "agent",
    permissionMode: "auto",
    idempotencyKey: "delegate:parent:call:0",
    deviceContexts: [],
  });
  expect(run.published[run.published.length - 1]).toMatchObject({
    type: "delegation.updated",
    delegation: {
      children: [
        { taskId: "child-1", goal: "France", state: "running" },
        { taskId: "child-2", goal: "Japan", state: "running" },
      ],
    },
  });
});

it("a retried call doesn't start its children again", async () => {
  await start({ tasks: [{ goal: "One" }], browser: false });
  await start({ tasks: [{ goal: "One" }], browser: false });
  expect(run.created).toHaveLength(1);
});

it("a legacy sub-agent without native approval can't start its own", async () => {
  await rememberRun("parent", "chat", { agentId: "agent" } as AiInvocationRequest, [], {
    account: "me",
    parentRunId: "root",
  });
  await expect(start({ tasks: [{ goal: "a" }], browser: false })).rejects.toThrow(
    "Sub-agents can't",
  );
});

it("validates engine and model identifiers before launching any tasks", async () => {
  for (const choice of [
    { engine: "" },
    { engine: "codex --flag" },
    { engine: ["codex"] },
    { model: null },
    { model: "--unsafe" },
    { model: "x".repeat(201) },
    { model: "not a model" },
  ]) {
    await expect(
      start({ tasks: [{ goal: "first" }, { goal: "second", ...choice }] }),
    ).rejects.toBeInstanceOf(LocalToolRejected);
  }
  expect(run.created).toHaveLength(0);
});

it("merges concurrent appends, refreshes without losing siblings, and preserves settled results", async () => {
  const { childrenOf, saveChildren } = await import("./delegation_tools");
  const { rows, beforeSwap } = await import("./run-state/fake_misty_db.test_support");
  const child = {
    callId: "first",
    runId: "one",
    taskIndex: 0,
    goal: "goal",
    state: "running",
    answer: "",
    error: "",
  };
  const second = { ...child, callId: "second", runId: "two" };
  beforeSwap.hook = () => {
    rows.set("me/run/delegation:parent", JSON.stringify({ children: [second] }));
  };
  expect(await saveChildren("me", "parent", [child])).toEqual([second, child]);
  const settled = { ...child, state: "completed", answer: "done" };
  await Promise.all([
    saveChildren("me", "parent", [settled]),
    saveChildren("me", "parent", [{ ...second, state: "failed", error: "bad" }]),
  ]);
  await saveChildren("me", "parent", [second, child]);
  expect(await childrenOf("me", "parent")).toEqual([
    { ...second, state: "failed", error: "bad" },
    settled,
  ]);
  await expect(saveChildren("me", "parent", [{ ...child, runId: "other" }])).rejects.toThrow(
    "already started",
  );
});

it("deduplicates concurrent retries while separate calls remain independent", async () => {
  run.follow.mockResolvedValue({ state: "completed", events: [] });
  const batch = { tasks: [{ goal: "same" }], browser: false };
  await Promise.all([
    start(batch),
    start(batch),
    start({ tasks: [{ goal: "separate" }], browser: false }, "other"),
  ]);
  expect(run.created.map((row) => row.idempotencyKey).sort()).toEqual([
    "delegate:parent:call:0",
    "delegate:parent:other:0",
  ]);
  const { childrenOf } = await import("./delegation_tools");
  const goals = (await childrenOf("me", "parent")).map((row) => row.goal);
  expect(goals.sort()).toEqual(["same", "separate"]);
});
