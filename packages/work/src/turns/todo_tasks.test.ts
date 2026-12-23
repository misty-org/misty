import { describe, expect, it } from "vitest";
import { showsTodos, todoTasks } from "./todo_tasks";

const todos = [
  { content: "Write it", status: "complete" as const },
  { content: "Test it", status: "active" as const },
  { content: "Ship it" },
];

describe("todoTasks", () => {
  it("shows the one under way only while the turn runs", () => {
    expect(todoTasks(todos, true).map((task) => task.state)).toEqual([
      "done",
      "working",
      "pending",
    ]);
    expect(todoTasks(todos, false).map((task) => task.state)).toEqual([
      "done",
      "pending",
      "pending",
    ]);
  });

  it("hides a finished list once its turn is over", () => {
    const done = [{ content: "Write it", status: "complete" as const }];
    expect(showsTodos(done, true)).toBe(true);
    expect(showsTodos(done, false)).toBe(false);
    expect(showsTodos(todos, false)).toBe(true);
  });
});
