import { beforeEach, describe, expect, it, vi } from "vitest";
import { dockLeaves } from "@/features/app-windows";
import { useWorkspaceStore } from "@/features/app-windows/tabs/use_workspace_store";

const { openNewTab, openWorkspaceRoute, openWorkspaceRouteAt, openWorkspaceRouteIn } =
  await import("./space_navigation");

const panes = () => dockLeaves(useWorkspaceStore.getState().layout.root);

beforeEach(() => {
  useWorkspaceStore.getState().reset();
});

describe("opening routes in the workspace", () => {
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
