import { describe, expect, it } from "vitest";
import { branchName, assigneeChange, assigneeValue } from "./TaskMenus";
import { checklistOf, filterTasks, noFilter, sortTasks, type TaskSortField } from "./task_view";
import type { SpaceTask } from "./task_types";

function task(fields: Partial<SpaceTask>): SpaceTask {
  return {
    id: fields.key ?? "t",
    space_id: "s",
    project_id: "p",
    number: 1,
    key: "WEB-1",
    title: "A task",
    description: "",
    status: "todo",
    priority: "none",
    rank: "V",
    label_ids: [],
    fields: {},
    subtask_count: 0,
    subtasks_done: 0,
    pull_requests: [],
    can_manage: true,
    revision: 1,
    created_at: "2028-01-01T00:00:00Z",
    updated_at: "2028-01-01T00:00:00Z",
    ...fields,
  };
}

describe("task lists", () => {
  it("finds tasks by title or key and by who has them", () => {
    const tasks = [
      task({ key: "WEB-1", title: "Fix the menu", assignee_user_id: "me" }),
      task({ key: "WEB-2", title: "Draft the email" }),
    ];
    expect(filterTasks(tasks, { ...noFilter, query: "menu" }).map((t) => t.key)).toEqual(["WEB-1"]);
    expect(filterTasks(tasks, { ...noFilter, query: "web-2" }).map((t) => t.key)).toEqual([
      "WEB-2",
    ]);
    const mine = { subject: "assignee" as const, values: ["user:me"], negated: false };
    expect(filterTasks(tasks, { ...noFilter, subjects: [mine] }).map((t) => t.key)).toEqual([
      "WEB-1",
    ]);
    const nobody = { subject: "assignee" as const, values: ["none"], negated: false };
    expect(filterTasks(tasks, { ...noFilter, subjects: [nobody] }).map((t) => t.key)).toEqual([
      "WEB-2",
    ]);
    expect(
      filterTasks(tasks, { ...noFilter, subjects: [{ ...nobody, negated: true }] }).map(
        (t) => t.key,
      ),
    ).toEqual(["WEB-1"]);
  });

  it("sorts by hand-set order, priority and due date", () => {
    const tasks = [
      task({ key: "WEB-1", rank: "b", priority: "low", due_on: "2028-03-01" }),
      task({ key: "WEB-2", rank: "a", priority: "urgent" }),
      task({ key: "WEB-3", rank: "c", priority: "high", due_on: "2028-02-01" }),
    ];
    const by = (field: TaskSortField, descending = false) =>
      sortTasks(tasks, { field, descending });
    expect(by("manual").map((t) => t.key)).toEqual(["WEB-2", "WEB-1", "WEB-3"]);
    expect(by("priority", true).map((t) => t.key)).toEqual(["WEB-2", "WEB-3", "WEB-1"]);
    expect(by("due").map((t) => t.key)).toEqual(["WEB-3", "WEB-1", "WEB-2"]);
  });

  it("counts the ticked items of a description's checklist", () => {
    expect(checklistOf("- [x] one\n- [ ] two\n* [X] three")).toEqual({ done: 2, total: 3 });
    expect(checklistOf("no list")).toBeUndefined();
  });

  it("names a task's branch after its key and title", () => {
    expect(branchName(task({ key: "WEB-35", title: "Safari: mobile menu stays open!" }))).toBe(
      "web-35-safari-mobile-menu-stays-open",
    );
  });

  it("turns an assignee pick into the change the server takes", () => {
    expect(assigneeChange("agent:scout")).toEqual({
      assignee_agent_id: "scout",
      assignee_user_id: "",
    });
    expect(assigneeChange("user:u1")).toEqual({ assignee_user_id: "u1", assignee_agent_id: "" });
    expect(assigneeChange("")).toEqual({ assignee_user_id: "", assignee_agent_id: "" });
    expect(assigneeValue(task({ assignee_agent_id: "scout" }))).toBe("agent:scout");
  });
});
