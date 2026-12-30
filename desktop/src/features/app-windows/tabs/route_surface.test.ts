import { describe, expect, it } from "vitest";
import { workspaceSurfaceFromRoute } from "./route_surface";

describe("Top-level Chats routes", () => {
  it.each(["/chats", "/chats/dm_1"])("keeps %s in one chats tab", (route) => {
    expect(workspaceSurfaceFromRoute(route)).toMatchObject({
      surfaceId: "chats",
      groupKey: "tool:chats",
      instanceKey: "chats",
      instancePolicy: "single",
      route,
    });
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
});

describe("browser workspace deep links", () => {
  it.each(["/settings", "/account", "/signin", "/register"])(
    "keeps %s outside the workspace",
    (route) => {
      expect(workspaceSurfaceFromRoute(route)).toBeNull();
    },
  );
  it.each(["/", "/new", "/browser/web-aaaaaaaa", "/apps/journal", "/discover"])(
    "opens nothing for %s",
    (route) => {
      expect(workspaceSurfaceFromRoute(route)).toBeNull();
    },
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
});

it("restores Space tools as split-capable surfaces in the current global workspace", () => {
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

it("supports top-level skills route", () => {
  expect(workspaceSurfaceFromRoute("/skills")).toMatchObject({
    groupKey: "app:skills",
    title: "Skills",
  });
});
