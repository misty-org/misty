import { act, cleanup, render } from "@testing-library/react";
import { MemoryRouter } from "react-router-dom";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { useWorkspaceStore } from "@/features/app-windows/tabs/use_workspace_store";
import { tabSides } from "@/shell/docking_layout";
import { dockingGeometry } from "./docking_geometry";
import { WorkspaceCanvas } from "./WorkspaceCanvas";

const lifecycle = vi.hoisted(() => ({ mount: vi.fn(), unmount: vi.fn() }));
vi.mock("./WorkspaceDockTree", async () => {
  const { useEffect } = await import("react");
  return {
    WorkspaceDockTree: () => {
      useEffect(() => {
        lifecycle.mount();
        return () => {
          lifecycle.unmount();
        };
      }, []);
      return <div data-testid="preserved-surface" />;
    },
  };
});
vi.mock("./dock_split_fit", () => ({
  minimumForWorkspaceViews: () => ({ width: 280, height: 180 }),
}));
beforeEach(() => {
  vi.stubGlobal("matchMedia", () => ({
    matches: false,
    addEventListener: vi.fn(),
    removeEventListener: vi.fn(),
  }));
});
afterEach(async () => {
  // The window's bars read their state as they open. Let that land before the page goes away.
  await act(() => new Promise<void>((resolve) => setTimeout(resolve)));
  cleanup();
  vi.unstubAllGlobals();
});
it("moves the tab sidebar without remounting open work or rewriting the pane layout", () => {
  useWorkspaceStore.getState().reset();
  lifecycle.mount.mockClear();
  lifecycle.unmount.mockClear();
  const initial = useWorkspaceStore.getState().layout;
  const view = (tabs: (typeof tabSides)[number]) => {
    const geometry = dockingGeometry({ navigation: tabs === "left" ? "right" : "left", tabs });
    return (
      <MemoryRouter>
        <div style={geometry.frame}>
          <section style={geometry.content}>
            <WorkspaceCanvas tabPosition={tabs} />
          </section>
        </div>
      </MemoryRouter>
    );
  };
  const { rerender, getByTestId } = render(view("left"));
  const surface = getByTestId("preserved-surface");
  for (const tabs of [...tabSides, ...tabSides]) {
    rerender(view(tabs));
    expect(getByTestId("preserved-surface")).toBe(surface);
    expect(useWorkspaceStore.getState().layout).toEqual(initial);
  }
  expect(lifecycle.mount).toHaveBeenCalledTimes(1);
  expect(lifecycle.unmount).not.toHaveBeenCalled();
});
it("keeps tab panels direct children of the pane frame so its rounded corner applies", () => {
  useWorkspaceStore.getState().reset();
  const { container } = render(
    <MemoryRouter>
      <WorkspaceCanvas tabPosition="left" />
    </MemoryRouter>,
  );
  expect(
    container.querySelector('[data-workspace-panes] > [role="tabpanel"][data-slot="pane-frame"]'),
  ).not.toBeNull();
});

it.each(["/browser", "/agents"])("keeps the shared framed pane outline at %s", (route) => {
  useWorkspaceStore.getState().reset();
  useWorkspaceStore.getState().newTab(route);
  const { container } = render(
    <MemoryRouter>
      <WorkspaceCanvas tabPosition="left" />
    </MemoryRouter>,
  );
  const shell = container.querySelector("[data-workspace-panes]");
  expect(shell?.classList.contains("[--pane-edge:transparent]")).toBe(false);
});
