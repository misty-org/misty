import { beforeEach, expect, it, vi } from "vitest";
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

const site = { id: "site", space_id: "home", key: "WEB" } as SpaceTeam;

beforeEach(() => {
  kept.value = null;
  home.chats.setState({ spaceId: "home", spaces: [{ id: "home" }, { id: "club" }] });
  useTasks.setState({ scope: "home", openTeams: {}, teams: [], views: {}, displays: {}, filters: {} });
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
