import { beforeEach, expect, it, vi } from "vitest";
import { noFilter } from "@misty/work/tasks/task_view";
import type { SpaceTask, SpaceTeam } from "@misty/work/tasks/task_types";

const kept = vi.hoisted(() => ({ value: null as unknown }));
const home = vi.hoisted(() => {
  type Chats = { spaceId: string; spaces: { id: string }[] };
  const listeners = new Set<(now: Chats, before: Chats) => void>();
  let state: Chats = { spaceId: "home", spaces: [{ id: "home" }, { id: "club" }] };
  const chats = {
    getState: () => state,
    setState: (change: Partial<Chats>) => {
      const before = state;
      state = { ...state, ...change };
      for (const heard of listeners) heard(state, before);
    },
    subscribe: (heard: (now: Chats, before: Chats) => void) => {
      listeners.add(heard);
      return () => listeners.delete(heard);
    },
  };
  return { chats, server: vi.fn() };
});
vi.mock("./server", () => ({ server: home.server, signHostProof: vi.fn(), ServerError: class ServerError extends Error {} }));
vi.mock("./chat_store", () => ({ currentUserId: () => "me", useChats: home.chats }));
vi.mock("./kept", () => ({ keptOnPhone: () => ({ getItem: () => kept.value, setItem: () => undefined, removeItem: () => undefined }) }));

import { inScope, useTasks } from "./task_store";

const openView = () => {
  const { scope, views } = useTasks.getState();
  return views[scope]?.activeId;
};
const site = { id: "site", space_id: "home", key: "WEB" } as SpaceTeam;

beforeEach(() => {
  kept.value = null;
  home.chats.setState({ spaceId: "home", spaces: [{ id: "home" }, { id: "club" }] });
  useTasks.setState({ scope: "home", openTeams: {}, teams: [], views: {}, displays: {}, filters: {} });
});

it("gives lists kept before this version the new views, and keeps a view the person made", async () => {
  kept.value = {
    version: 0,
    state: {
      scope: "site",
      projects: [site],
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
  expect(views.map(({ name }) => name)).toEqual(["My tasks", "Created by me", "Active", "Backlog", "All tasks", "Launch"]);
  expect(views.at(-1)?.layout).toBe("list");
  expect(openView()).toBe("view-4");
});

it("starts every Space with how the list of all Spaces looked, on the team that was open", async () => {
  const mine = { views: [{ id: "view-7", name: "Launch", layout: "board" }], activeId: "view-7" };
  kept.value = { version: 2, state: { scope: "site", teams: [site], views: { all: mine }, displays: { "all:view-7": { groupBy: "priority" } }, filters: {} } };
  await useTasks.persist.rehydrate();
  const { scope, openTeams, views, displays } = useTasks.getState();
  expect([scope, openTeams]).toEqual(["site", { home: "site" }]);
  expect([views.home?.activeId, views.club?.activeId]).toEqual(["view-7", "view-7"]);
  expect(displays["club:view-7"]).toEqual({ groupBy: "priority" });
});

it("comes back to the team a Space was left on", () => {
  useTasks.setState({ teams: [site] });
  useTasks.getState().show("site");
  home.chats.setState({ spaceId: "club" });
  expect(useTasks.getState().scope).toBe("club");
  home.chats.setState({ spaceId: "home" });
  expect(useTasks.getState().scope).toBe("site");
  useTasks.getState().show("home");
  expect([useTasks.getState().scope, useTasks.getState().openTeams]).toEqual(["home", {}]);
});

it("turns what was kept while teams were called projects into teams, and reads their tasks again", async () => {
  kept.value = {
    version: 1,
    state: {
      scope: "site",
      projects: [site],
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
  expect(displays["home:all"]).toEqual({ groupBy: "team", hidden: ["team", "due"], folded: ["team:site", "todo"] });
  expect(filters["home:all"]?.subjects).toEqual([{ subject: "team", values: ["site"], negated: false }]);
});

it("keeps what this version stored about projects as it is", async () => {
  kept.value = { version: 3, state: { displays: { "home:all": { groupBy: "project" } }, projects: [{ id: "launch" }] } };
  await useTasks.persist.rehydrate();
  const { displays, projects } = useTasks.getState();
  expect([displays["home:all"]?.groupBy, projects.length]).toEqual(["project", 1]);
});

it("keeps a list to its Space or its team", () => {
  const task = { team_id: "site", space_id: "home" } as SpaceTask;
  expect([inScope(task, "home"), inScope(task, "site"), inScope(task, "trip"), inScope(task, "club")]).toEqual([true, true, false, false]);
});

it("says why when a server doesn't know teams yet, and shows none", async () => {
  home.chats.setState({ spaces: [{ id: "home" }] });
  home.server.mockImplementation((path: string) => (path.endsWith("/teams") ? Promise.reject(new Error("Not found")) : Promise.resolve({})));
  useTasks.setState({ ready: false, teams: [] });
  await useTasks.getState().load();
  const { ready, problem, teams } = useTasks.getState();
  expect([ready, problem, teams]).toEqual([false, "Not found", []]);
});
