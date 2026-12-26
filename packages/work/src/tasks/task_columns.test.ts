import { expect, it } from "vitest";
import { needsPriority } from "./task_columns";
import { defaultColumns, type TeamSetup } from "./task_types";

const columns = [...defaultColumns, { id: "next", name: "Up next", kind: "todo", position: 9 }];
const setup = { team_id: "web", triage: true, triage_priority: true, columns } as TeamSetup;
const task = { status: "triage", priority: "none" } as const;

it("asks for a priority only where a task is accepted without one", () => {
  expect(needsPriority(task, { status: "todo" }, setup)).toBe(true);
  expect(needsPriority(task, { column_id: "next" }, setup)).toBe(true);
  expect(needsPriority(task, { status: "todo", priority: "low" }, setup)).toBe(false);
  expect(needsPriority({ ...task, priority: "high" }, { status: "todo" }, setup)).toBe(false);
  expect(needsPriority({ ...task, status: "backlog" }, { status: "todo" }, setup)).toBe(false);
});

it("lets a task be declined, finished or changed in triage without one", () => {
  for (const change of [
    { status: "canceled" },
    { status: "done" },
    { title: "Dark mode" },
  ] as const)
    expect(needsPriority(task, change, setup)).toBe(false);
  const off = { ...setup, triage_priority: false };
  expect(needsPriority(task, { status: "todo" }, off)).toBe(false);
  expect(needsPriority(task, { status: "todo" }, undefined)).toBe(false);
});
