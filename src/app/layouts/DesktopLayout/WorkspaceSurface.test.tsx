import { cleanup, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import type { ReactNode } from "react";
import type { WorkspaceView } from "@/features/app-windows/tabs/workspace_views";
import { WorkspaceSurface } from "./WorkspaceSurface";

vi.mock("@/features/app-windows", async (importOriginal) => ({
  ...(await importOriginal<Record<string, unknown>>()),
  WorkspaceViewRouteScope: ({ children }: { children: ReactNode }) => children,
}));
vi.mock("@/features/spaces/overview/SpaceWorkspaceSurface", async () => {
  const { lazy, Suspense } = await import("react");
  const FailedModule = lazy(() =>
    Promise.reject(new TypeError("Importing a module script failed.")),
  );
  return {
    SpaceWorkspaceSurface: () => (
      <Suspense>
        <FailedModule />
      </Suspense>
    ),
  };
});

const agentsTab: WorkspaceView = {
  id: "agents",
  surfaceId: "agents",
  groupKey: "tool:agents",
  instanceKey: "agents",
  title: "Agents",
  route: "/agents",
  sidebarVisible: true,
  state: null,
  createdAt: 1,
  lastFocusedAt: 1,
};
const spaceTab: WorkspaceView = {
  ...agentsTab,
  id: "space",
  surfaceId: "space",
  groupKey: "space:one",
  route: "/spaces/one",
};

beforeEach(() => {
  vi.spyOn(console, "error").mockImplementation(() => {});
  localStorage.clear();
});
afterEach(cleanup);

it("can navigate to another surface after a tab failed", async () => {
  const { rerender, container } = render(<WorkspaceSurface tab={spaceTab} />);
  await screen.findByText("This tab could not be loaded");
  rerender(<WorkspaceSurface tab={agentsTab} />);
  expect(screen.queryByText("This tab could not be loaded")).toBeNull();
  expect(container.firstElementChild).toBeTruthy();
});

it("does not reset workspace snapshots when retrying a failed module request", async () => {
  localStorage.setItem("misty.providers.multipanel.v1", "saved-layout");
  localStorage.setItem("misty.explorer.fileTable.columnOrder", "saved-columns");
  render(<WorkspaceSurface tab={spaceTab} />);
  fireEvent.click(await screen.findByRole("button", { name: "Reload Misty" }));
  expect(localStorage.getItem("misty.providers.multipanel.v1")).toBe("saved-layout");
  expect(localStorage.getItem("misty.explorer.fileTable.columnOrder")).toBe("saved-columns");
  expect(localStorage.getItem("misty.explorer.resetWorkspaceOnNextLoad.v1")).toBeNull();
});

it("shows a new tab idle, and keeps it idle when the empty pane is clicked", () => {
  const { container } = render(<WorkspaceSurface tab={{ ...agentsTab, placeholder: true }} />);
  expect(container.querySelector(".misty-fly-area")).toBeTruthy();
  fireEvent.click(container.firstElementChild!);
  expect(container.querySelector(".misty-fly-area")).toBeTruthy();
  expect(screen.queryByText("This tab could not be loaded")).toBeNull();
});
