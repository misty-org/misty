import { beforeEach, describe, expect, it } from "vitest";
import { dockLeaves, workspaceSurfaceFromRoute } from "@/features/app-windows";
import { useWorkspaceStore } from "@/features/app-windows/tabs/use_workspace_store";
import {
  dockRouteFits,
  dockSplitFits,
  dropZoneAt,
  dropZoneLabels,
  dropZoneRect,
  minimumForWorkspaceViews,
  nearestSide,
} from "./dock_split_fit";

const rect = new DOMRect(100, 50, 400, 200);
const roomy = { width: 4000, height: 3000 };
const cramped = { width: 300, height: 200 };

function addSurface(route: string) {
  useWorkspaceStore.getState().addSurface(workspaceSurfaceFromRoute(route)!);
}

function focusedPane() {
  const { layout } = useWorkspaceStore.getState();
  return dockLeaves(layout.root).find((pane) => pane.id === layout.focusedPaneId)!;
}

describe("drop zones", () => {
  it("picks the edge the pointer is near, and the middle otherwise", () => {
    expect(dropZoneAt(rect, 110, 150)).toBe("left");
    expect(dropZoneAt(rect, 490, 150)).toBe("right");
    expect(dropZoneAt(rect, 300, 55)).toBe("up");
    expect(dropZoneAt(rect, 300, 245)).toBe("down");
    expect(dropZoneAt(rect, 300, 150)).toBe("center");
  });

  it("always finds a side when there is no middle", () => {
    expect(nearestSide(rect, 200, 150)).toBe("left");
    expect(nearestSide(rect, 400, 150)).toBe("right");
    expect(nearestSide(rect, 300, 100)).toBe("up");
    expect(nearestSide(rect, 300, 200)).toBe("down");
  });

  it("previews each half of the pane, inset from its edges", () => {
    expect(dropZoneRect(rect, "center")).toMatchObject({ x: 106, y: 56, width: 388, height: 188 });
    expect(dropZoneRect(rect, "left")).toMatchObject({ x: 106, width: 191, height: 188 });
    expect(dropZoneRect(rect, "right")).toMatchObject({ x: 106 + 388 - 191, width: 191 });
    expect(dropZoneRect(rect, "up")).toMatchObject({ y: 56, width: 388, height: 91 });
    expect(dropZoneRect(rect, "down")).toMatchObject({ y: 56 + 188 - 91, height: 91 });
  });

  it("names every zone", () => {
    expect(Object.keys(dropZoneLabels).sort()).toEqual(["center", "down", "left", "right", "up"]);
  });
});

describe("split fitting", () => {
  beforeEach(() => useWorkspaceStore.getState().reset());

  it("takes the largest minimum of the views in a pane", () => {
    expect(minimumForWorkspaceViews([])).toEqual({ width: 280, height: 180 });
    const agents = useWorkspaceStore.getState().addSurface({
      surfaceId: "work",
      key: "app:workbench",
      title: "Build",
      route: "/build",
    } as never);
    expect(minimumForWorkspaceViews([agents])).toEqual({ width: 360, height: 240 });
  });

  it("always lets a view open in the middle", () => {
    const pane = focusedPane();
    expect(dockSplitFits(pane, cramped, "center", pane.views[0]!)).toBe(true);
    expect(dockRouteFits(pane, cramped, "center", "/settings")).toBe(true);
  });

  it("refuses to split off a pane's only view", () => {
    const pane = focusedPane();
    expect(dockSplitFits(pane, roomy, "right", pane.views[0]!)).toBe(false);
  });

  it("splits when there is room and refuses when the window is too small", () => {
    addSurface("/spaces/team/tasks");
    const open = focusedPane();
    const moving = { ...open.views[0]!, id: "moving-view" };
    const pane = { ...open, views: [...open.views, moving] };
    expect(dockSplitFits(pane, roomy, "right", moving)).toBe(true);
    expect(dockSplitFits(pane, cramped, "right", moving)).toBe(false);
  });

  it("opens a route beside a pane only for a route that has a surface", () => {
    addSurface("/spaces/team/tasks");
    const pane = focusedPane();
    expect(dockRouteFits(pane, roomy, "down", "/settings")).toBe(false);
    expect(dockRouteFits(pane, roomy, "down", "/build")).toBe(true);
    expect(dockRouteFits(pane, cramped, "down", "/build")).toBe(false);
    expect(dockRouteFits({ ...pane, views: [] }, roomy, "down", "/build")).toBe(false);
  });
});
