import { describe, expect, it } from "vitest";
import { landing, nudge, reschedule, shiftDates, taskSpan, undoing } from "./task_moves";
import type { SpaceTask } from "./task_types";

const task = (id: string, more: Partial<SpaceTask> = {}) =>
  ({
    id,
    rank: id,
    title: id,
    team_id: "p",
    status: "todo",
    priority: "none",
    label_ids: [],
    fields: {},
    ...more,
  }) as SpaceTask;

describe("a dropped task", () => {
  const list = [task("a"), task("b", { team_id: "other" }), task("c")];

  it("lands after the nearest task of its own team", () => {
    expect(landing(task("x"), list, "c")).toEqual({ after: "a" });
    expect(landing(task("x"), list, "a")).toEqual({ after: "" });
    expect(landing(task("x"), list, null)).toEqual({ after: "c" });
    expect(landing(task("x"), list, "gone")).toEqual({ after: "c" });
  });
});

it("nudges a task among its own, and stops at both ends", () => {
  const list = [task("a"), task("b"), task("c")];
  expect(nudge(list[1]!, list, "up")).toEqual({ after: "" });
  expect(nudge(list[1]!, list, "down")).toEqual({ after: "c" });
  expect(nudge(list[0]!, list, "up")).toBeUndefined();
  expect(nudge(list[2]!, list, "bottom")).toBeUndefined();
  expect(nudge(list[2]!, list, "top")).toEqual({ after: "" });
});

describe("undoing", () => {
  it("puts back only what a change touched", () => {
    const was = task("b", { due_on: "2026-12-28", priority: "high", fields: { size: "L" } });
    expect(undoing(was, { due_on: "2027-01-02" }, [])).toEqual({ due_on: "2026-12-28" });
    expect(undoing(was, { assignee_user_id: "me", start_on: "2026-12-27" }, [])).toEqual({
      assignee_user_id: "",
      start_on: "",
    });
    expect(undoing(was, { fields: { size: "S", team: "web" } }, [])).toEqual({
      fields: { size: "L", team: "" },
    });
  });

  it("puts a card back in its column and its place", () => {
    const list = [task("a"), task("b", { column_id: "doing", status: "in_progress" }), task("c")];
    expect(undoing(list[1]!, { status: "done", after: "c" }, list)).toEqual({
      column_id: "doing",
      after: "a",
    });
    expect(
      undoing(task("d", { status: "backlog", column_id: "old" }), { column_id: "x" }, []),
    ).toEqual({ status: "backlog" });
  });
});

it("moves both dates, and gives a one-day task no start", () => {
  const both = task("a", { start_on: "2026-12-30", due_on: "2027-01-02" });
  expect(shiftDates(both, 3)).toEqual({ start_on: "2027-01-02", due_on: "2027-01-05" });
  const one = task("b", { due_on: "2026-12-30" });
  expect(reschedule(one, "2026-12-31", "2026-12-31")).toEqual({ due_on: "2026-12-31" });
  expect(reschedule(one, "2026-12-31", "2027-01-01")).toEqual({
    start_on: "2026-12-31",
    due_on: "2027-01-01",
  });
  expect(taskSpan(one)).toEqual({ from: "2026-12-30", to: "2026-12-30" });
  expect(taskSpan(task("c"))).toBeUndefined();
});
