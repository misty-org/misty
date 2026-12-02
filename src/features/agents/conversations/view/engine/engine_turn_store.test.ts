import { describe, expect, it } from "vitest";
import type { AiInvocationEvent } from "@/features/agents/runs/invocations/invocation_types";
import { reduceEngineTurn, type EngineTurn } from "./engine_turn_store";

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

const run = (events: Array<Record<string, unknown>>) =>
  events.reduce(
    (turn, event, index) =>
      reduceEngineTurn(turn, { id: `e${index}`, ...event } as unknown as AiInvocationEvent),
    blank,
  );

describe("engine turn", () => {
  it("folds the thinking once the answer starts", () => {
    const turn = run([
      { type: "thinking.delta", delta: "Let me look." },
      { type: "response.delta", delta: "Done" },
    ]);
    expect(turn.thinking).toBe("Let me look.");
    expect(turn.answering).toBe(true);
  });

  it("keeps a question until it is settled", () => {
    const turn = run([
      { type: "engine.question", requestId: "q1", questions: [] },
      { type: "engine.question_settled", requestId: "q1" },
    ]);
    expect(turn.asks).toEqual([{ requestId: "q1", questions: [], settled: true }]);
  });

  it("applies todo snapshots and patches", () => {
    const turn = run([
      {
        type: "engine.todos",
        replace: true,
        items: [{ content: "a", status: "active" }, { content: "b" }],
      },
      { type: "engine.todos", replace: false, items: [{ content: "a", status: "complete" }] },
    ]);
    expect(turn.todos.map((todo) => todo.status)).toEqual(["complete", undefined]);
  });

  it("nests a sub-agent's rows under the Task that started it", () => {
    const turn = run([
      { type: "tool.started", toolCallId: "task", toolName: "Task" },
      {
        type: "tool.detail",
        toolCallId: "task",
        toolName: "Task",
        activity: { input: { description: "Find the bug" } },
      },
      { type: "tool.started", toolCallId: "read", toolName: "Read", parentToolCallId: "task" },
      { type: "tool.completed", toolCallId: "read", toolName: "Read" },
      { type: "tool.completed", toolCallId: "task", toolName: "Task" },
    ]);
    expect(turn.helpers).toHaveLength(1);
    expect(turn.helpers[0]).toMatchObject({ title: "Find the bug", state: "done" });
    expect(turn.helpers[0].steps).toEqual([{ id: "read", name: "Read", state: "completed" }]);
  });

  it("keeps one helper per id from the engine's helper events", () => {
    const turn = run([
      {
        type: "helper.started",
        helperId: "h1",
        kind: "task",
        state: "working",
        title: "Run tests",
      },
      { type: "tool.started", toolCallId: "bash", toolName: "Bash", parentToolCallId: "h1" },
      { type: "helper.updated", helperId: "h1", kind: "task", state: "working" },
      { type: "tool.completed", toolCallId: "h1", toolName: "Task" },
      { type: "helper.ended", helperId: "h1", kind: "task", state: "done", summary: "All pass" },
      { type: "helper.updated", helperId: "h1", kind: "task", state: "working" },
    ]);
    expect(turn.helpers).toEqual([
      {
        id: "h1",
        kind: "task",
        title: "Run tests",
        state: "done",
        summary: "All pass",
        steps: [{ id: "bash", name: "Bash", state: "running" }],
        told: true,
      },
    ]);
  });

  it("keeps the engine's explanation over its task list", () => {
    const turn = run([
      { type: "engine.todos", replace: true, items: [{ content: "a" }], explanation: "Why" },
    ]);
    expect(turn.todosNote).toBe("Why");
  });

  it("settles everything when the run ends", () => {
    const turn = run([
      { type: "engine.question", requestId: "q1", questions: [] },
      { type: "engine.compaction", active: true },
      { type: "invocation.canceled", state: "canceled" },
    ]);
    expect(turn.ended).toBe(true);
    expect(turn.compacting).toBe(false);
    expect(turn.asks[0].settled).toBe(true);
  });
});
