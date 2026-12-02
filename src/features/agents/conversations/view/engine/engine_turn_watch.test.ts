import { beforeEach, expect, it, vi } from "vitest";
import type { AiInvocationEvent } from "@/features/agents/runs/invocations/invocation_types";

const listeners = vi.hoisted(() => [] as Array<(runId: string, event: unknown) => void>);
const follow = vi.hoisted(() => vi.fn());

vi.mock("@/features/agents/runs/local-run/local_run_events", () => ({
  watchAllRunEvents: (listener: (runId: string, event: unknown) => void) => {
    listeners.push(listener);
    return () => undefined;
  },
}));
vi.mock("@/features/agents/runs/invocations/invocation_subscription", () => ({
  readRunFollow: follow,
}));

import {
  endedState,
  reduceEngineTurn,
  restoreEngineTurn,
  useEngineTurnStore,
  watchEngineTurns,
  type EngineTurn,
} from "./engine_turn_store";

const blank: EngineTurn = {
  thinking: "",
  answering: false,
  asks: [],
  todos: [],
  planDraft: "",
  compacting: false,
  background: 0,
  helpers: [],
  tools: {},
  ended: false,
};

const event = (value: Record<string, unknown>) => value as unknown as AiInvocationEvent;
const run = (events: Array<Record<string, unknown>>, from = blank) =>
  events.map(event).reduce(reduceEngineTurn, from);

beforeEach(() => {
  useEngineTurnStore.setState({ byRun: {} });
  follow.mockReset();
});

it("builds the plan as it is drafted and keeps its review's outcome", () => {
  const turn = run([
    { type: "engine.plan_draft", text: "1. Read", replace: false },
    { type: "engine.plan_draft", text: "\n2. Edit", replace: false },
  ]);
  expect(turn.planDraft).toBe("1. Read\n2. Edit");
  expect(run([{ type: "engine.plan_draft", text: "New", replace: true }], turn).planDraft).toBe(
    "New",
  );
  const reviewed = run(
    [
      { type: "engine.plan_review", review: { planId: "p1", status: "pending", text: "Plan" } },
      { type: "engine.plan_settled", planId: "other", status: "approved" },
    ],
    turn,
  );
  expect(reviewed.planDraft).toBe("");
  expect(reviewed.plan?.status).toBe("pending");
  expect(
    run([{ type: "engine.plan_settled", planId: "p1", status: "approved" }], reviewed).plan?.status,
  ).toBe("approved");
});

it("shows a retry until the answer resumes, and the engine's model and background work", () => {
  const retrying = run([
    { type: "response.delta", delta: "a" },
    { type: "engine.retry", attempt: 2, max: 5, message: "Overloaded" },
  ]);
  expect(retrying.retry).toEqual({ attempt: 2, max: 5, message: "Overloaded" });
  const resumed = run([{ type: "response.delta", delta: "b" }], retrying);
  expect(resumed.retry).toBeUndefined();
  expect(run([{ type: "response.delta", delta: "c" }], resumed)).toBe(resumed);
  const model = run([
    { type: "engine.model", model: "big", effort: "high" },
    { type: "engine.model" },
    { type: "engine.background", pending: 2 },
    { type: "unknown.kind" },
  ]);
  expect(model).toMatchObject({ model: "big", effort: "high", background: 2 });
});

it("fails a helper's unfinished steps when the run fails, and leaves finished helpers alone", () => {
  const turn = run([
    { type: "tool.started", toolCallId: "task", toolName: "Task" },
    { type: "tool.started", toolCallId: "read", toolName: "Read", parentToolCallId: "task" },
    { type: "tool.started", toolCallId: "read", toolName: "Read", parentToolCallId: "task" },
    { type: "tool.detail", toolCallId: "read", activity: { detail: "a.ts" } },
    { type: "tool.started", toolCallId: "b", toolName: "Bash", parentToolCallId: "other" },
    { type: "tool.failed", toolCallId: "other", toolName: "Task" },
    { type: "invocation.failed", state: "failed" },
  ]);
  const task = turn.helpers.find((helper) => helper.id === "task")!;
  expect(task.state).toBe("failed");
  expect(task.steps).toEqual([{ id: "read", name: "Read", state: "failed", detail: "a.ts" }]);
  expect(turn.helpers.find((helper) => helper.id === "other")!.state).toBe("failed");
  const completed = run([
    { type: "tool.started", toolCallId: "x", toolName: "Read", parentToolCallId: "h" },
    { type: "invocation.completed", state: "completed" },
  ]);
  expect(completed.helpers[0]!.state).toBe("done");
  expect(endedState("working" as never)).toBe(false);
});

it("names a helper from its task's goal", () => {
  const turn = run([
    { type: "tool.started", toolCallId: "task", toolName: "Task" },
    {
      type: "tool.detail",
      toolCallId: "task",
      activity: { input: { prompt: "  ", subagent_type: "explorer" } },
    },
    { type: "helper.started", helperId: "task", state: "working" },
  ]);
  expect(turn.helpers[0]).toMatchObject({ title: "explorer", kind: "agent" });
});

it("keeps each run's turn from the run events it hears", () => {
  watchEngineTurns();
  watchEngineTurns();
  expect(listeners).toHaveLength(1);
  const hear = listeners[0]!;
  hear("run-1", { type: "response.delta", delta: "x" });
  hear("run-1", { type: "message.delta" });
  expect(useEngineTurnStore.getState().byRun["run-1"]).toBeUndefined();
  hear("run-1", { type: "thinking.delta", delta: "Hm" });
  hear("run-1", { type: "invocation.completed" });
  expect(useEngineTurnStore.getState().byRun["run-1"]).toMatchObject({
    thinking: "Hm",
    ended: true,
  });
});

it("restores a past run's turn once, only when the engine said something of its own", async () => {
  follow.mockResolvedValueOnce({ events: [{ type: "response.delta", delta: "x" }] });
  await restoreEngineTurn("plain");
  expect(useEngineTurnStore.getState().byRun.plain).toBeUndefined();
  follow.mockRejectedValueOnce(new Error("gone"));
  await restoreEngineTurn("missing");
  follow.mockResolvedValueOnce({
    events: [{ type: "thinking.delta", delta: "Looking" }, { type: "invocation.completed" }],
  });
  await restoreEngineTurn("past");
  expect(useEngineTurnStore.getState().byRun.past).toMatchObject({
    thinking: "Looking",
    ended: true,
  });
  await restoreEngineTurn("past");
  expect(follow).toHaveBeenCalledTimes(3);
});
