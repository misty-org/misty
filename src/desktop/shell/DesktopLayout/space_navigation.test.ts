import { beforeEach, describe, expect, it, vi } from "vitest";
import { allLayoutViews, dockLeaves } from "@/features/app-windows";
import { useWorkspaceStore } from "@/features/app-windows/tabs/use_workspace_store";

const {
  openSidebarRoute,
  openNewTab,
  openWorkspaceRoute,
  openWorkspaceRouteAt,
  openWorkspaceRouteIn,
} = await import("./space_navigation");

const panes = () => dockLeaves(useWorkspaceStore.getState().layout.root);

beforeEach(() => {
  useWorkspaceStore.getState().reset();
});

describe("opening routes in the workspace", () => {
  it("navigates in the original tab and keeps back history across sidebar pages", () => {
    const workspace = () => useWorkspaceStore.getState();
    const routes = [
      "/spaces/s1/ai",
      "/spaces/s1/tasks",
      "/spaces/s1/artifacts",
      "/spaces/s1/agents",
      "/home/friends",
      "/home/messages/test",
    ];
    const onOpen = vi.fn();
    for (const route of routes) {
      openSidebarRoute(route, onOpen);
      const views = allLayoutViews(workspace().layout);
      expect(views).toHaveLength(1);
      expect(views[0]).toMatchObject({ route, id: onOpen.mock.calls[0]![0].id });
    }
    expect(workspace().navigatePane(-1)?.route).toBe("/home/friends");
    expect(workspace().navigatePane(-1)).toMatchObject({
      route: "/spaces/s1/agents",
      surfaceId: "space",
    });
  });

  it("returns to an existing filtered Projects tab without losing its filter", () => {
    const open = vi.fn();
    openSidebarRoute("/spaces/team/tasks?filter=pending", open);
    openSidebarRoute("/home/friends", open, { metaKey: true, ctrlKey: false });
    openSidebarRoute("/spaces/team/tasks", open);
    expect(open).toHaveBeenLastCalledWith(
      expect.objectContaining({
        id: open.mock.calls[0]![0].id,
        route: "/spaces/team/tasks?filter=pending",
      }),
    );
    expect(allLayoutViews(useWorkspaceStore.getState().layout)).toHaveLength(2);
  });

  it.each(["ctrlKey", "metaKey"])("opens a copy only on %s and returns to the original", (key) => {
    const route = "/spaces/s1/tasks";
    const onOpen = vi.fn();
    openSidebarRoute(route, onOpen);
    const original = onOpen.mock.calls[0]![0].id;
    openSidebarRoute(route, onOpen, { ctrlKey: key === "ctrlKey", metaKey: key === "metaKey" });
    expect(onOpen.mock.calls[1]![0].id).not.toBe(original);
    openSidebarRoute(route, onOpen);
    expect(onOpen.mock.calls[2]![0].id).toBe(original);
    expect(allLayoutViews(useWorkspaceStore.getState().layout)).toHaveLength(2);
  });

  it("opens a route's surface and hands back its view on that route", () => {
    const onOpen = vi.fn();
    openWorkspaceRoute("/agents?agent=scout", onOpen);
    expect(onOpen.mock.calls[0]![0]).toMatchObject({
      surfaceId: "agents",
      route: "/agents?agent=scout",
    });
    openWorkspaceRoute("/settings", onOpen);
    expect(onOpen).toHaveBeenCalledTimes(1);
  });

  it("opens a route as a tab or beside the focused pane", () => {
    const onOpen = vi.fn();
    openWorkspaceRouteIn("/spaces/s1/files", "tab", onOpen);
    expect(panes()).toHaveLength(1);
    openWorkspaceRouteIn("/agents?agent=a", "right", onOpen);
    expect(panes().length).toBeGreaterThan(1);
    expect(onOpen.mock.calls[1]![0].route).toBe("/agents?agent=a");
    openWorkspaceRouteIn("/welcome", "down", onOpen);
    expect(onOpen).toHaveBeenCalledTimes(2);
  });

  it("opens a route split against a given pane", () => {
    const onOpen = vi.fn();
    openWorkspaceRouteIn("/spaces/s1/files", "tab", onOpen);
    const paneId = useWorkspaceStore.getState().layout.focusedPaneId;
    openWorkspaceRouteAt("/agents?agent=a", paneId, "down", onOpen);
    expect(onOpen).toHaveBeenCalledTimes(2);
    expect(panes().length).toBeGreaterThan(1);
    openWorkspaceRouteAt("/signin", paneId, "down", onOpen);
    expect(onOpen).toHaveBeenCalledTimes(2);
  });

  it("opens a new tab with nothing picked yet", () => {
    const onOpen = vi.fn();
    openNewTab(onOpen);
    expect(onOpen).toHaveBeenCalledTimes(1);
  });
});
