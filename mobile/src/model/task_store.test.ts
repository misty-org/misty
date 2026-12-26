import { beforeEach, expect, it, vi } from "vitest";
import { noFilter } from "@misty/work/tasks/task_view";
import type { SpaceTask } from "@misty/work/tasks/task_types";

const kept = vi.hoisted(() => ({ value: null as unknown }));
const home = vi.hoisted(() => ({ spaces: [] as { id: string }[], server: vi.fn() }));
vi.mock("./server", () => ({ server: home.server, signHostProof: vi.fn(), ServerError: class ServerError extends Error {} }));
vi.mock("./chat_store", () => ({ currentUserId: () => "me", useChats: { getState: () => ({ spaces: home.spaces }) } }));
vi.mock("./kept", () => ({ keptOnPhone: () => ({ getItem: () => kept.value, setItem: () => undefined, removeItem: () => undefined }) }));

import { inScope, openCalendarView, useTasks } from "./task_store";

const openView = () => {
  const { scope, views } = useTasks.getState();
  return views[scope]?.activeId;
};

beforeEach(() => {
  kept.value = null;
  useTasks.setState({ scope: "all", views: {} });
});

it("opens the calendar as a view of the list, in place of the tab it was", () => {
  openCalendarView();
  expect(openView()).toBe("calendar");
});

it("gives lists kept before this version the new views, and keeps a view the person made", async () => {
  kept.value = {
    version: 0,
    state: {
      scope: "site",
      projects: [],
      views: {
        site: {
          activeId: "view-4",
          views: [
            { id: "tasks", name: "Tasks", layout: "list" },
            { id: "board", name: "Board", layout: "board" },
            { id: "view-4", name: "Launch", layout: "calendar" },
          ],
        },
      },
    },
  };
  await useTasks.persist.rehydrate();
  const { views } = useTasks.getState().views.site!;
  expect(views.map(({ name }) => name)).toEqual(["My tasks", "Created by me", "Active", "Backlog", "All tasks", "Calendar", "Launch"]);
  expect(openView()).toBe("view-4");
});

it("turns what was kept while teams were called projects into teams, and reads their tasks again", async () => {
  kept.value = {
    version: 1,
    state: {
      scope: "site",
      projects: [{ id: "site", space_id: "home", key: "WEB" }],
      setups: [{ project_id: "site" }],
      tasks: [{ id: "one", project_id: "site" }],
      labels: [{ id: "bug" }],
      views: {},
      displays: { "all:all": { groupBy: "project", hidden: ["project", "due"], folded: ["project:site", "todo"] } },
      filters: { "all:all": { ...noFilter, subjects: [{ subject: "project", values: ["site"], negated: false }] } },
    },
  };
  await useTasks.persist.rehydrate();
  const { scope, teams, setups, projects, cycles, tasks, labels, displays, filters } = useTasks.getState();
  expect([teams, setups, projects, cycles, tasks]).toEqual([[], [], [], [], []]);
  expect([scope, labels.length]).toEqual(["site", 1]);
  expect(displays["all:all"]).toEqual({ groupBy: "team", hidden: ["team", "due"], folded: ["team:site", "todo"] });
  expect(filters["all:all"]?.subjects).toEqual([{ subject: "team", values: ["site"], negated: false }]);
});

it("keeps what this version stored about projects as it is", async () => {
  kept.value = { version: 2, state: { displays: { "all:all": { groupBy: "project" } }, projects: [{ id: "launch" }] } };
  await useTasks.persist.rehydrate();
  const { displays, projects } = useTasks.getState();
  expect([displays["all:all"]?.groupBy, projects.length]).toEqual(["project", 1]);
});

it("keeps a team's list to that team", () => {
  const task = { team_id: "site" } as SpaceTask;
  expect([inScope(task, "all"), inScope(task, "site"), inScope(task, "trip")]).toEqual([true, true, false]);
});

it("says why when a server doesn't know teams yet, and shows none", async () => {
  home.spaces = [{ id: "home" }];
  home.server.mockImplementation((path: string) => (path.endsWith("/teams") ? Promise.reject(new Error("Not found")) : Promise.resolve({})));
  useTasks.setState({ ready: false, teams: [] });
  await useTasks.getState().load();
  const { ready, problem, teams } = useTasks.getState();
  expect([ready, problem, teams]).toEqual([false, "Not found", []]);
});
