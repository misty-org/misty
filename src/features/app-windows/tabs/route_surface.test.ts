import { describe, expect, it } from "vitest";
import { isRetiredWebRoute, workspaceSurfaceFromRoute } from "./route_surface";

describe("Top-level Chats and Work routes", () => {
  it.each(["/chats", "/chats/dm_1"])("keeps %s in one chats tab", (route) => {
    expect(workspaceSurfaceFromRoute(route)).toMatchObject({
      surfaceId: "chats",
      groupKey: "tool:chats",
      instanceKey: "chats",
      instancePolicy: "single",
      route,
    });
    expect(isRetiredWebRoute(route)).toBe(false);
  });
  it.each(["/home", "/home/friends", "/home/messages/dm_1", "/home/library", "/home/agents"])(
    "treats legacy %s as retired",
    (route) => {
      expect(workspaceSurfaceFromRoute(route)).toBeNull();
      expect(isRetiredWebRoute(route)).toBe(true);
    },
  );
});

describe("browser workspace deep links", () => {
  it.each(["/settings", "/account", "/signin", "/register"])(
    "keeps %s outside the workspace",
    (route) => {
      expect(workspaceSurfaceFromRoute(route)).toBeNull();
    },
  );
  it.each(["/", "/new", "/browser/web-aaaaaaaa", "/apps/journal", "/discover"])(
    "opens nothing for %s, which once opened a web page for the person",
    (route) => {
      expect(workspaceSurfaceFromRoute(route)).toBeNull();
      expect(isRetiredWebRoute(route)).toBe(true);
    },
  );
  it.each(["/agents", "/apps/agents", "/spaces/family/chat", "/settings", "/scheduled"])(
    "doesn't take %s for a web page's route",
    (route) => expect(isRetiredWebRoute(route)).toBe(false),
  );
  it.each(["/files", "/apps/files"])(
    "no longer opens %s as a tool; Files moved to Kura",
    (route) => {
      expect(workspaceSurfaceFromRoute(`${route}?path=%2FUsers%2Fada&select=notes.txt`)).toBeNull();
    },
  );
  it("keeps agent run links intact", () => {
    expect(workspaceSurfaceFromRoute("/agents?run=task-1")).toMatchObject({
      surfaceId: "agents",
      route: "/agents?run=task-1",
    });
  });
});

it("restores Space tools as split-capable surfaces in the current global workspace", () => {
  expect(workspaceSurfaceFromRoute("/spaces/family/agents")).toMatchObject({
    surfaceId: "space",
    groupKey: "space:family:agents",
    title: "Agents",
    route: "/spaces/family/agents",
  });
  expect(workspaceSurfaceFromRoute("/spaces/family/tasks")).toMatchObject({
    surfaceId: "space",
    groupKey: "space:family:tasks",
    title: "Tasks",
    route: "/spaces/family/tasks",
  });
  for (const old of ["/spaces/family/files", "/spaces/family/library", "/spaces/family/media"])
    expect(workspaceSurfaceFromRoute(old)).toMatchObject({ groupKey: "space:family:space" });
  expect(workspaceSurfaceFromRoute("/spaces")).toMatchObject({ surfaceId: "space" });
});

it("opens the retired Scheduled link as Agents", () => {
  expect(workspaceSurfaceFromRoute("/scheduled?task=weekly")).toMatchObject({
    surfaceId: "agents",
    groupKey: "tool:agents",
    route: "/agents",
  });
});

it.each([
  ["agent-tasks", "Tasks"],
  ["agent-threads", "Agent threads"],
  ["automations", "Automations"],
  ["skills", "Skills"],
])("separates %s from Projects and preserves scope", (tool, title) => {
  const route = "/spaces/team/" + tool;
  expect(workspaceSurfaceFromRoute(route)).toMatchObject({
    surfaceId: "space",
    groupKey: "space:team:" + tool,
    instanceKey: "team:" + tool,
    title,
    route,
  });
});
it("supports top-level skills route", () => {
  expect(workspaceSurfaceFromRoute("/skills")).toMatchObject({
    groupKey: "app:skills",
    title: "Skills",
  });
});

it("identifies private draft records without displaying any draft data in tab metadata", () => {
  const id = "438626b0-eb1a-4a11-85d6-fd6a2d8d7212";
  expect(workspaceSurfaceFromRoute("/draft")).toMatchObject({
    title: "Drafts",
    surfaceId: "agents",
  });
  expect(workspaceSurfaceFromRoute("/draft/" + id)).toMatchObject({
    title: "Local draft",
    instanceKey: "draft:" + id,
    groupKey: "app:drafts",
  });
  for (const suffix of ["/text", "?prompt=hello", "#title"])
    expect(workspaceSurfaceFromRoute("/draft/" + id + suffix)).toBeNull();
});
