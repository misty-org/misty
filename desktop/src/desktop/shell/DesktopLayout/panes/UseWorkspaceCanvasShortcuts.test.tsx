import { act, cleanup, renderHook } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { invokeShortcutCommand } from "@/features/shortcuts";
import { useWorkspaceStore } from "@/features/app-windows/tabs/use_workspace_store";
import { workspaceSurfaceFromRoute } from "@/features/app-windows/tabs/route_surface";

const host = vi.hoisted(() => ({
  bounds: [] as { id: string; x: number; y: number; width: number; height: number }[],
  toward: null as string | null,
  canClose: true,
  openNewWindow: vi.fn(async () => undefined),
  closeWindow: vi.fn(async () => undefined),
  flush: vi.fn(async () => undefined),
}));

vi.mock("@/features/app-windows", async (importOriginal) => ({
  ...(await importOriginal<Record<string, unknown>>()),
  paneBoundsFromDocument: () => host.bounds,
  paneIdInDirection: () => host.toward,
  canCloseWorkspaceView: () => host.canClose,
  openNewWindow: host.openNewWindow,
  closeWindow: host.closeWindow,
  flushWorkspaceRecovery: host.flush,
}));

const { useDockingMode, usePaneSwapMode } = await import("@/features/app-windows");
const { useWorkspaceCanvasShortcuts } = await import("./use_workspace_canvas_shortcuts");

const focused = () => useWorkspaceStore.getState().layout.focusedPaneId;

function setup() {
  const openTab = vi.fn();
  const splitWorkspacePane = vi.fn(() => null);
  renderHook(() => useWorkspaceCanvasShortcuts({ openTab, splitWorkspacePane }));
  return { openTab, splitWorkspacePane };
}

beforeEach(() => {
  useWorkspaceStore.getState().reset();
  host.bounds = [];
  host.toward = null;
  host.canClose = true;
  host.openNewWindow.mockClear();
  host.closeWindow.mockClear();
  host.flush.mockClear();
});
afterEach(cleanup);

describe("pane shortcuts", () => {
  it("moves focus to the pane in a direction and opens its tab", () => {
    useWorkspaceStore.getState().addSurface({
      surfaceId: "work",
      groupKey: "app:workbench",
      title: "Build",
      route: "/build",
    } as never);
    const { openTab } = setup();
    expect(invokeShortcutCommand("workspace.focus_pane_left")).toBe(false);
    host.toward = focused();
    for (const direction of ["left", "up", "right", "down"])
      expect(invokeShortcutCommand(`workspace.focus_pane_${direction}`)).toBe(true);
    expect(openTab).toHaveBeenCalledTimes(4);
  });

  it("splits the focused pane only when it has room", () => {
    const { splitWorkspacePane } = setup();
    expect(invokeShortcutCommand("workspace.split_right")).toBe(false);
    host.bounds = [{ id: focused(), x: 0, y: 0, width: 300, height: 200 }];
    expect(invokeShortcutCommand("workspace.split_down")).toBe(false);
    host.bounds = [{ id: focused(), x: 0, y: 0, width: 3000, height: 2000 }];
    expect(invokeShortcutCommand("workspace.split_right")).toBe(true);
    expect(invokeShortcutCommand("workspace.split_down")).toBe(true);
    expect(splitWorkspacePane).toHaveBeenNthCalledWith(1, focused(), "right");
    expect(splitWorkspacePane).toHaveBeenNthCalledWith(2, focused(), "down");
  });

  it("closes a pane only while there is more than one", () => {
    setup();
    expect(invokeShortcutCommand("workspace.close_pane")).toBe(false);
    useWorkspaceStore.getState().openSurface(workspaceSurfaceFromRoute("/spaces/s1/files")!);
    useWorkspaceStore.getState().splitPane(focused(), "right");
    const before = useWorkspaceStore.getState().layout.root;
    expect(before.type).not.toBe("leaf");
    expect(invokeShortcutCommand("workspace.close_pane")).toBe(true);
    expect(useWorkspaceStore.getState().layout.root.type).toBe("leaf");
  });
});

describe("window shortcuts", () => {
  it("opens a new window", () => {
    setup();
    expect(invokeShortcutCommand("workspace.new_window")).toBe(true);
    expect(host.openNewWindow).toHaveBeenCalledTimes(1);
  });

  it("saves the workspace before closing the window, when it may close", async () => {
    setup();
    host.canClose = false;
    expect(invokeShortcutCommand("workspace.close_window")).toBe(false);
    host.canClose = true;
    host.flush.mockRejectedValueOnce(new Error("disk full"));
    expect(invokeShortcutCommand("workspace.close_window")).toBe(true);
    await act(async () => undefined);
    expect(host.flush).toHaveBeenCalledTimes(1);
    expect(host.closeWindow).toHaveBeenCalledTimes(1);
  });

  it("arranges panes only on a page with tabs", () => {
    setup();
    expect(invokeShortcutCommand("workspace.arrange_panes")).toBe(false);
    useWorkspaceStore.getState().openSurface(workspaceSurfaceFromRoute("/calendar")!);
    expect(invokeShortcutCommand("workspace.arrange_panes")).toBe(true);
    expect(useDockingMode.getState().on).toBe(true);
    invokeShortcutCommand("workspace.arrange_panes");
    expect(useDockingMode.getState().on).toBe(false);
  });

  it("starts and cancels swapping panes", () => {
    setup();
    const start = vi.fn();
    const cancel = vi.fn();
    usePaneSwapMode.setState({ sourceId: null, start, cancel } as never);
    invokeShortcutCommand("workspace.swap_panel_next");
    expect(start).toHaveBeenCalledTimes(1);
    usePaneSwapMode.setState({ sourceId: "pane-1" } as never);
    invokeShortcutCommand("workspace.swap_panel_next");
    expect(cancel).toHaveBeenCalledTimes(1);
  });
});
