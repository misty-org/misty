import { describe, expect, it } from "vitest";
import {
  choicePicked,
  filterName,
  filterOptionCount,
  filterWords,
  operatorOf,
  operatorsFor,
  resetFilters,
  setChoice,
  setOperator,
  subjectFilter,
  type FilterFrom,
} from "./task_filters";
import { labelChoices } from "./task_labels";
import type { SpaceTask, TaskLabel } from "./task_types";
import { filterTasks, noFilter, setSubject } from "./task_view";

const label = (id: string, space_id: string, name: string) =>
  ({ id, space_id, name, tone: 1, position: 0 }) as TaskLabel;
const from: FilterFrom = {
  members: [
    { user_id: "me", name: "Alex" },
    { user_id: "sam", name: "Sam" },
  ],
  labels: [label("t1", "team", "Bug"), label("f1", "family", "Bug"), label("t2", "team", "Docs")],
  teams: [{ id: "site", name: "Website" }],
  me: "me",
};
const task = (id: string, more: Partial<SpaceTask> = {}) =>
  ({
    id,
    title: id,
    description: "",
    key: id,
    status: "todo",
    priority: "none",
    label_ids: [],
    created_at: "2026-12-01T00:00:00Z",
    updated_at: "2026-12-01T00:00:00Z",
    ...more,
  }) as SpaceTask;

describe("a filter", () => {
  it("reads as a sentence, and as a view's name", () => {
    let filter = setChoice(noFilter, "priority", "high", true);
    const words = () => filterWords(subjectFilter(filter, "priority"), from);
    expect(words()).toBe("High");
    expect(filterName(filter, from)).toBe("High");
    filter = setChoice(filter, "priority", "urgent", true);
    expect(words().split(", ").sort()).toEqual(["High", "Urgent"]);
    filter = setChoice(filter, "priority", "low", true);
    expect(words()).toBe("3 picked");
    filter = setOperator(
      setChoice(noFilter, "priority", "high", true),
      subjectFilter(setChoice(noFilter, "priority", "high", true), "priority"),
      "not",
    );
    expect(filterName(filter, from)).toBe("Not High");
    const item = subjectFilter(filter, "priority");
    expect(operatorsFor(item, []).find(({ value }) => value === operatorOf(item, []))?.label).toBe(
      "is not",
    );
  });

  it("stays in its place when it changes, and goes when nothing is picked", () => {
    const both = setChoice(setChoice(noFilter, "status", "todo", true), "priority", "high", true);
    const changed = setChoice(both, "status", "done", true);
    expect(changed.subjects.map(({ subject }) => subject)).toEqual(["status", "priority"]);
    const status = subjectFilter(both, "status");
    expect(setSubject(both, { ...status, values: [] }).subjects).toHaveLength(1);
    expect(resetFilters({ ...both, query: "launch" })).toEqual({ query: "launch", subjects: [] });
  });

  it("treats a label of the same name in two Spaces as one", () => {
    const choices = labelChoices(from.labels);
    expect(choices.map(({ name }) => name)).toEqual(["Bug", "Docs"]);
    const bug = choices[0]!;
    const tasks = [
      task("a", { label_ids: ["t1"] }),
      task("b", { label_ids: ["f1"] }),
      task("c", { label_ids: ["t2"] }),
    ];
    const filter = setChoice(noFilter, "labels", bug.value, true);
    expect(choicePicked(subjectFilter(filter, "labels"), bug.value)).toBe(true);
    expect(filterTasks(tasks, filter).map(({ id }) => id)).toEqual(["a", "b"]);
    expect(filterOptionCount("labels", bug.value, tasks)).toBe(2);
  });
});
