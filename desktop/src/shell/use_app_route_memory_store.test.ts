import { beforeEach, describe, expect, it } from "vitest";
import { isRememberableAppRoute, useAppRouteMemoryStore } from "./use_app_route_memory_store";

describe("workspace route memory", () => {
  beforeEach(() => {
    localStorage.clear();
    useAppRouteMemoryStore.getState().resetAppRoute();
  });

  it("starts in Build and keeps agent conversation destinations", () => {
    expect(useAppRouteMemoryStore.getState().lastAppRoute).toBe("/build");
    useAppRouteMemoryStore.getState().rememberAppRoute("/agents?conversation=thread-1");
    expect(useAppRouteMemoryStore.getState().lastAppRoute).toBe("/agents?conversation=thread-1");
    useAppRouteMemoryStore.getState().rememberAppRoute("/editor?file=notes.md");
    expect(useAppRouteMemoryStore.getState().lastAppRoute).toBe("/build");
  });

  it("does not remember retired tools, overlays, or external URLs", () => {
    useAppRouteMemoryStore.getState().rememberAppRoute("/agents");
    for (const route of [
      "/code",
      "/store",
      "/discover",
      "/settings",
      "/account",
      "https://example.com",
      "//example.com",
      "/browser-evil",
    ]) {
      expect(isRememberableAppRoute(route)).toBe(false);
      useAppRouteMemoryStore.getState().rememberAppRoute(route);
    }
    expect(useAppRouteMemoryStore.getState().lastAppRoute).toBe("/agents");
  });

  it.each(["/code", "/marketplace", "/home", "/apps/browser", "/editor"])(
    "recovers an old %s startup into Build",
    async (lastAppRoute) => {
      localStorage.setItem(
        "misty:app-route-memory",
        JSON.stringify({ state: { lastAppRoute, lastSpacesRoute: "/spaces/old" }, version: 0 }),
      );
      await useAppRouteMemoryStore.persist.rehydrate();
      expect(useAppRouteMemoryStore.getState().lastAppRoute).toBe("/build");
      expect(useAppRouteMemoryStore.getState()).not.toHaveProperty("lastSpacesRoute");
    },
  );
});

it.each(["/spaces/project/files", "/tasks", "/browser", "/files", "/bots", "/calendar"])(
  "remembers %s across reloads",
  async (route) => {
    useAppRouteMemoryStore.getState().rememberAppRoute(route);
    await useAppRouteMemoryStore.persist.rehydrate();
    expect(useAppRouteMemoryStore.getState().lastAppRoute).toBe(route);
  },
);
