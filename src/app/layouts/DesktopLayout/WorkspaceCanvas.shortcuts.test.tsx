import { invokeShortcutCommand } from "@/features/shortcuts";
import { ShortcutRuntime } from "@/app/ShortcutRuntime";
import "@/app/feature_seams";
import {
  allLayoutViews,
  dockLeaves,
  dockTreeViews,
  useWorkspaceStore,
  workspaceSurfaceFromRoute,
} from "@/features/app-windows";
import { act, cleanup, fireEvent, render, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { MemoryRouter, useLocation, useNavigate } from "react-router-dom";
import { WorkspaceCanvas } from "./WorkspaceCanvas";
import { useSearchDialog } from "./search/search_store";

vi.mock("./WorkspaceDockTree", () => ({
  WorkspaceDockTree: (props: {
    focusedPaneId: string;
    onSplitPane: (paneId: string, direction: "right" | "down") => string | null;
  }) => (
    <div data-testid="workspace-dock">
      <button type="button" onClick={() => props.onSplitPane(props.focusedPaneId, "down")}>
        Split down
      </button>
    </div>
  ),
}));
vi.mock("./dock_split_fit", () => ({
  minimumForWorkspaceViews: () => ({ width: 280, height: 180 }),
}));

function LocationProbe() {
  const location = useLocation();
  const navigate = useNavigate();
  return (
    <>
      <output data-testid="location">{`${location.pathname}${location.search}`}</output>
      <button onClick={() => navigate(-1)}>Go back in shell</button>
    </>
  );
}

describe("WorkspaceCanvas virtual window shortcuts", () => {
  const originalAnimate = HTMLElement.prototype.animate;
  const animate = vi.fn(() => ({ cancel: vi.fn() }) as unknown as Animation);

  beforeEach(() => {
    animate.mockClear();
    Object.defineProperty(HTMLElement.prototype, "animate", {
      configurable: true,
      value: animate,
    });
    Object.defineProperty(navigator, "platform", { configurable: true, value: "MacIntel" });
    useWorkspaceStore.persist.clearStorage();
    useWorkspaceStore.getState().reset();
    useSearchDialog.getState().setOpen(false);
  });
  afterEach(() => {
    cleanup();
    if (originalAnimate) HTMLElement.prototype.animate = originalAnimate;
    else delete (HTMLElement.prototype as Partial<HTMLElement>).animate;
    Object.defineProperty(navigator, "platform", { configurable: true, value: "Linux x86_64" });
  });

  it("opens Search from the tab strip's +, adding no tab or shell history", () => {
    useSearchDialog.getState().setOpen(false);
    const ui = render(
      <MemoryRouter initialEntries={["/before", "/browser"]} initialIndex={1}>
        <WorkspaceCanvas />
        <LocationProbe />
      </MemoryRouter>,
    );
    fireEvent.click(ui.getByRole("button", { name: "New tab" }));
    expect(useSearchDialog.getState().open).toBe(true);
    expect(allLayoutViews(useWorkspaceStore.getState().layout)).toEqual([]);
    expect(ui.getByTestId("location").textContent).toBe("/browser");
    act(() => useSearchDialog.getState().setOpen(false));
    fireEvent.click(ui.getByRole("button", { name: "Go back in shell" }));
    expect(ui.getByTestId("location").textContent).toBe("/before");
  });

  it("leaves the final tab closed, and the new-tab command opens Search", async () => {
    useSearchDialog.getState().setOpen(false);
    const initial = useWorkspaceStore.getState().openSurface(workspaceSurfaceFromRoute("/agents")!);
    render(
      <MemoryRouter initialEntries={["/agents"]}>
        <ShortcutRuntime />
        <WorkspaceCanvas />
      </MemoryRouter>,
    );
    act(() => {
      expect(useWorkspaceStore.getState().closeView(initial.id)).toBe(true);
    });
    await waitFor(() => expect(allLayoutViews(useWorkspaceStore.getState().layout)).toEqual([]));
    act(() => void invokeShortcutCommand("workspace.new_tab"));
    expect(allLayoutViews(useWorkspaceStore.getState().layout)).toEqual([]);
    expect(useSearchDialog.getState().open).toBe(true);
  });

  it("opens a new Agents page in a split while preserving the Agents panel", async () => {
    const request = workspaceSurfaceFromRoute("/agents");
    if (!request) throw new Error("Expected Agents surface");
    const agents = useWorkspaceStore.getState().openSurface(request);
    const view = render(
      <MemoryRouter initialEntries={[agents.route]}>
        <LocationProbe />
        <WorkspaceCanvas />
      </MemoryRouter>,
    );
    fireEvent.click(view.getByRole("button", { name: "Split down" }));
    await waitFor(() => {
      const layout = useWorkspaceStore.getState().layout;
      const panes = dockLeaves(layout.root);
      expect(panes).toHaveLength(2);
      const focused = panes.find((pane) => pane.id === layout.focusedPaneId);
      expect(focused?.views.find((tab) => tab.id === focused.activeViewId)).toMatchObject({
        title: "Agents",
        route: "/agents",
        surfaceId: "agents",
        placeholder: true,
      });
      expect(dockTreeViews(layout.root)).toContainEqual(
        expect.objectContaining({ id: agents.id, surfaceId: "agents" }),
      );
      expect(view.getByTestId("location").textContent).toBe("/agents");
    });
  });

  it("lists open pages as tabs that select and reorder", () => {
    useWorkspaceStore.getState().reset();
    const first = useWorkspaceStore
      .getState()
      .openSurface(workspaceSurfaceFromRoute("/spaces/s1/files")!);
    const second = useWorkspaceStore.getState().newTab();
    const view = render(
      <MemoryRouter initialEntries={["/agents"]}>
        <LocationProbe />
        <WorkspaceCanvas />
      </MemoryRouter>,
    );
    const strip = view.getByRole("tablist", { name: "Open pages" });
    expect(strip.querySelectorAll('[role="tab"]')).toHaveLength(2);
    expect(useWorkspaceStore.getState().layout.activeTabId).toBe(`layout:${second.id}`);
    fireEvent.click(view.getAllByRole("tab")[0]);
    expect(useWorkspaceStore.getState().layout.activeTabId).toBe(`layout:${first.id}`);
    act(() => {
      useWorkspaceStore.getState().reorderTabs([`layout:${second.id}`, `layout:${first.id}`]);
    });
    expect(view.getAllByRole("tab")[0].getAttribute("aria-selected")).toBe("false");
  });
});
