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
  it("opens /library as its own Library surface and labels Space social as Social", () => {
    expect(workspaceSurfaceFromRoute("/library")).toMatchObject({
      surfaceId: "chats",
      groupKey: "app:library",
      instanceKey: "library",
      instancePolicy: "single",
      title: "Library",
      route: "/library",
    });
    expect(workspaceSurfaceFromRoute("/spaces/family/social")).toMatchObject({
      surfaceId: "space",
      groupKey: "space:family:social",
      title: "Social",
    });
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
  it("no longer opens the old /apps/files link as a tool", () => {
    expect(workspaceSurfaceFromRoute("/apps/files?path=%2FUsers%2Fada")).toBeNull();
  });
  it.each([
    ["/browser", "browser"],
    ["/files?path=%2FUsers%2Fada", "files"],
  ])("opens %s as a page of its own", (route, instanceKey) => {
    expect(workspaceSurfaceFromRoute(route)).toMatchObject({
      instanceKey,
      instancePolicy: "single",
    });
  });
  it("opens Build for a saved Editor tab, a page that is gone", () => {
    expect(workspaceSurfaceFromRoute("/editor?workspace=local-1")).toMatchObject({
      surfaceId: "work",
      instanceKey: "workbench",
      instancePolicy: "single",
      title: "Build",
    });
  });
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
