import { beforeEach, describe, expect, it, vi } from "vitest";
import {
  activeLayoutView,
  allLayoutViews,
  dockLeaves,
  workspaceSurfaceFromRoute,
} from "@/features/app-windows";
import { useWorkspaceStore } from "@/features/app-windows/tabs/use_workspace_store";

const {
  openSidebarRoute,
  openWorkPage,
  openWorkspaceRoute,
  openWorkspaceRouteAt,
  openWorkspaceRouteIn,
} = await import("./space_navigation");

const panes = () => dockLeaves(useWorkspaceStore.getState().layout.root);

beforeEach(() => {
  useWorkspaceStore.getState().reset();
});

describe("opening routes in the workspace", () => {
  it("keeps one view for each page, and the Library gives way to what opens in it", () => {
    const workspace = () => useWorkspaceStore.getState();
    const onOpen = vi.fn();
    for (const route of [
      "/spaces/s1/ai",
      "/spaces/s1/tasks",
      "/spaces/s1/artifacts",
      "/spaces/s1/docs/one",
      "/chats",
      "/spaces/s1/chat?conversation=c1",
      "/build",
    ])
      openSidebarRoute(route, onOpen);
    expect(
      allLayoutViews(workspace().layout)
        .map((view) => view.route)
        .sort(),
    ).toEqual([
      "/build",
      "/spaces/s1/chat?conversation=c1",
      "/spaces/s1/docs/one",
      "/spaces/s1/tasks",
    ]);
    openWorkspaceRoute("/spaces/s1/docs/two", onOpen);
    expect(
      allLayoutViews(workspace().layout)
        .map((view) => view.route)
        .sort(),
    ).toEqual([
      "/build",
      "/spaces/s1/chat?conversation=c1",
      "/spaces/s1/docs/two",
      "/spaces/s1/tasks",
    ]);
  });

  it("returns to a filtered Tasks page without losing its filter", () => {
    const open = vi.fn();
    openSidebarRoute("/spaces/team/tasks?filter=pending", open);
    openSidebarRoute("/chats", open);
    openSidebarRoute("/spaces/team/tasks", open);
    expect(open).toHaveBeenLastCalledWith(
      expect.objectContaining({
        id: open.mock.calls[0]![0].id,
        route: "/spaces/team/tasks?filter=pending",
      }),
    );
    expect(allLayoutViews(useWorkspaceStore.getState().layout)).toHaveLength(2);
  });

  it("goes back through the threads of Build, and never into another page", () => {
    const store = () => useWorkspaceStore.getState();
    const open = vi.fn();
    openSidebarRoute("/chats", open);
    openWorkPage("/build?thread=one", open);
    openWorkPage("/build?thread=two", open);
    expect(store().navigatePane(-1)).toMatchObject({ route: "/build?thread=one" });
    expect(store().navigatePane(-1)).toBeNull();
    expect(store().navigatePane(1)).toMatchObject({ route: "/build?thread=two" });
  });

  it("folds a page that is open twice into one, with the other's place as a tab behind", () => {
    const store = () => useWorkspaceStore.getState();
    for (const route of ["/chats/one", "/build", "/chats/two"])
      store().addSurface({ ...workspaceSurfaceFromRoute(route)!, route });
    store().keepOnePerPage();
    expect(allLayoutViews(store().layout).map((view) => view.route)).toEqual([
      "/build",
      "/chats/two",
      "/chats/one",
    ]);
    expect(activeLayoutView(store().layout)?.route).toBe("/chats/two");
    const settled = store().layout;
    store().keepOnePerPage();
    expect(store().layout).toBe(settled);
  });

  it("opens a route's surface and hands back its view on that route", () => {
    const onOpen = vi.fn();
    openWorkspaceRoute("/build?agent=scout", onOpen);
    expect(onOpen.mock.calls[0]![0]).toMatchObject({
      surfaceId: "work",
      route: "/build?agent=scout",
    });
    openWorkspaceRoute("/settings", onOpen);
    expect(onOpen).toHaveBeenCalledTimes(1);
  });

  it("opens a route beside the focused pane", () => {
    const onOpen = vi.fn();
    openWorkspaceRoute("/spaces/s1/files", onOpen);
    expect(panes()).toHaveLength(1);
    openWorkspaceRouteIn("/build?agent=a", "right", onOpen);
    expect(panes().length).toBeGreaterThan(1);
    expect(onOpen.mock.calls[1]![0].route).toBe("/build?agent=a");
    openWorkspaceRouteIn("/welcome", "down", onOpen);
    expect(onOpen).toHaveBeenCalledTimes(2);
  });

  it("opens a route split against a given pane", () => {
    const onOpen = vi.fn();
    openWorkspaceRoute("/spaces/s1/files", onOpen);
    const paneId = useWorkspaceStore.getState().layout.focusedPaneId;
    openWorkspaceRouteAt("/build?agent=a", paneId, "down", onOpen);
    expect(onOpen).toHaveBeenCalledTimes(2);
    expect(panes().length).toBeGreaterThan(1);
    openWorkspaceRouteAt("/signin", paneId, "down", onOpen);
    expect(onOpen).toHaveBeenCalledTimes(2);
  });
});
