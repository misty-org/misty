import { describe, expect, it } from "vitest";
import { isRetiredWebRoute, workspaceSurfaceFromRoute } from "./route_surface";

describe("Personal Home", () => {
  it.each(["/home", "/home/friends", "/home/messages/dm_1", "/home/library", "/home/agents"])(
    "keeps %s in one account tab",
    (route) => {
      expect(workspaceSurfaceFromRoute(route)).toMatchObject({
        surfaceId: "home",
        groupKey: "tool:home",
        instanceKey: "home",
        instancePolicy: "single",
        route,
      });
      expect(isRetiredWebRoute(route)).toBe(false);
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
  it.each([
    "/",
    "/new",
    "/browser",
    "/browser?url=https%3A%2F%2Fexample.com",
    "/browser/web-aaaaaaaa",
    "/apps/journal",
    "/discover",
  ])("opens nothing for %s, which once opened a web page for the person", (route) => {
    expect(workspaceSurfaceFromRoute(route)).toBeNull();
    expect(isRetiredWebRoute(route)).toBe(true);
  });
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
    title: "Projects",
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
