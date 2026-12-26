import { describe, expect, it } from "vitest";
import {
  addView,
  builtInViews,
  defaultViews,
  filterTeam,
  filterSeed,
  layOutView,
  readTeamViews,
  removeView,
  renameView,
  viewFilter,
  viewHolds,
  viewSeed,
} from "./task_display";
import type { SpaceTask, TaskLabel } from "./task_types";
import { filterTasks, noFilter, type FilterSubject, type SubjectFilter } from "./task_view";

const task = (id: string, more: Partial<SpaceTask> = {}) =>
  ({
    id,
    title: id,
    description: "",
    key: id,
    status: "todo",
    priority: "none",
    label_ids: [],
    ...more,
  }) as SpaceTask;
const tasks = [
  task("todo"),
  task("mine", { assignee_user_id: "me", status: "in_review" }),
  task("later", { status: "backlog" }),
  task("done", { status: "done", assignee_user_id: "me" }),
];
const held = (viewId: string) =>
  tasks.filter((item) => viewHolds(viewId, item, "me")).map((item) => item.id);

describe("the views every list has", () => {
  it("holds what its name says", () => {
    expect(held("mine")).toEqual(["mine", "done"]);
    expect(held("active")).toEqual(["todo", "mine"]);
    expect(held("backlog")).toEqual(["later"]);
    expect(held("all")).toHaveLength(4);
    expect(held("calendar")).toHaveLength(4);
  });

  it("keeps showing the same tasks as a filter, and a new task there shows up", () => {
    for (const { id } of builtInViews) {
      const filter = { ...noFilter, subjects: viewFilter(id, "me") };
      expect(filterTasks(tasks, filter).map((item) => item.id)).toEqual(held(id));
      expect(
        viewHolds(
          id,
          task("new", { created_by_user_id: "me", ...(viewSeed(id, "me") as Partial<SpaceTask>) }),
          "me",
        ),
      ).toBe(true);
    }
  });

  it("can't be renamed or removed, and the calendar stays a calendar", () => {
    expect(renameView(defaultViews, "active", "Mine")).toBe(defaultViews);
    expect(removeView(defaultViews, "active")).toBe(defaultViews);
    const calendar = { ...defaultViews, activeId: "calendar" };
    expect(layOutView(calendar, "board").views).toEqual(defaultViews.views);
    expect(layOutView(defaultViews, "board").views.find(({ id }) => id === "active")!.layout).toBe(
      "board",
    );
  });
});

it("reads views kept before these, without the ones a list used to start with", () => {
  const kept = readTeamViews({
    views: [
      { id: "tasks", name: "Tasks", layout: "list" },
      { id: "board", name: "Board", layout: "board" },
      { id: "roadmap", name: "Launch", layout: "timeline" },
      { id: "broken", name: "Broken", layout: "grid" },
    ],
    activeId: "board",
  })!;
  expect(kept.views.map(({ id }) => id)).toEqual([...builtInViews.map(({ id }) => id), "roadmap"]);
  expect(kept.activeId).toBe("active");
  expect(readTeamViews({ views: "none" })).toBeUndefined();
});

it("opens a made view, and the one beside it once it is gone", () => {
  const made = addView(defaultViews, "board");
  const own = made.views.at(-1)!;
  expect(own).toMatchObject({ name: "View 1", layout: "board" });
  expect(made.activeId).toBe(own.id);
  const left = removeView(made, own.id);
  expect(left.views).toEqual(defaultViews.views);
  // The one beside it is about the person rather than the list.
  expect(left.activeId).toBe("all");
});

describe("a task made while a filter is on", () => {
  const only = (subject: FilterSubject, values: string[], more: Partial<SubjectFilter> = {}) => ({
    ...noFilter,
    subjects: [{ subject, values, negated: false, ...more }],
  });
  const labels = [
    { id: "bug-team", space_id: "team", name: "Bug" },
    { id: "bug-home", space_id: "home", name: "Bug" },
    { id: "ui-team", space_id: "team", name: "UI" },
  ] as TaskLabel[];
  const seeded = (filter: typeof noFilter, spaceId = "team") =>
    filterSeed(filter, spaceId, labels, (userId) => userId !== "stranger");

  it("starts with what the filter asks for, so it shows up", () => {
    for (const filter of [
      only("priority", ["high", "urgent"]),
      only("assignee", ["user:sam"]),
      only("status", ["done", "in_review"]),
      only("labels", ["bug-team,bug-home"]),
      only("labels", ["bug-team,bug-home", "ui-team"], { all: true }),
      only("due", ["today"]),
    ])
      expect(filterTasks([task("new", seeded(filter) as Partial<SpaceTask>)], filter)).toHaveLength(
        1,
      );
  });

  it("takes the label of its own Space, and only people who are in it", () => {
    expect(seeded(only("labels", ["bug-team,bug-home"]), "home")).toEqual({
      label_ids: ["bug-home"],
    });
    expect(seeded(only("assignee", ["user:stranger"]))).toEqual({});
  });

  it("starts plain where the filter leaves things out", () => {
    expect(seeded(only("priority", ["high"], { negated: true }))).toEqual({});
    expect(seeded(only("assignee", ["none", "user:sam"]))).toEqual({});
    expect(seeded(only("status", ["done"]))).toEqual({});
  });

  it("goes in the filter's team when it names just one", () => {
    expect(filterTeam(only("team", ["site"]))).toBe("site");
    expect(filterTeam(only("team", ["site", "app"]))).toBeUndefined();
    expect(filterTeam(only("team", ["site"], { negated: true }))).toBeUndefined();
  });
});
