import { useUserStore } from "@/features/account/core";
import { invokeShortcutCommand } from "@/features/shortcuts";
import { configureStartupPreference } from "@/shell";
import { ShortcutRuntime } from "@/setup/ShortcutRuntime";
import "@/setup/feature_seams_desktop";
import {
  allLayoutViews,
  dockLeaves,
  dockTreeViews,
  useSpaceWindowStore,
  useWorkspaceStore,
  workspaceSurfaceFromRoute,
} from "@/features/app-windows";
import { act, cleanup, fireEvent, render, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { MemoryRouter, useLocation, useNavigate } from "react-router-dom";
import { WorkspaceCanvas } from "./WorkspaceCanvas";
import { useSearchDialog } from "./search/search_store";
import { useDesktopRouteEffects } from "./use_desktop_route_effects";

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

function StartupCanvas() {
  const location = useLocation();
  const navigate = useNavigate();
  useDesktopRouteEffects({
    location,
    navigate,
    lastAppRoute: "/spaces/work/files",
    lastNonSettingsRouteRef: { current: "" },
    openSettingsOverlay: vi.fn(),
  });
  return (
    <>
      <WorkspaceCanvas />
      <LocationProbe />
    </>
  );
}

describe("WorkspaceCanvas virtual window shortcuts", () => {
  const originalAccount = useUserStore.getState().accountId;
  const originalIdentity = useSpaceWindowStore.getState().identity;
  const originalAnimate = HTMLElement.prototype.animate;
  const animate = vi.fn(() => ({ cancel: vi.fn() }) as unknown as Animation);

  beforeEach(() => {
    vi.stubGlobal("matchMedia", (media: string) => ({
      media, matches: false, addEventListener: vi.fn(), removeEventListener: vi.fn(),
    }));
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
    vi.unstubAllGlobals();
    cleanup();
    localStorage.removeItem("misty:startup-preference:v1");
    useSpaceWindowStore.setState({ identity: originalIdentity });
    useUserStore.setState({ accountId: originalAccount });
    if (originalAnimate) HTMLElement.prototype.animate = originalAnimate;
    else delete (HTMLElement.prototype as Partial<HTMLElement>).animate;
    Object.defineProperty(navigator, "platform", { configurable: true, value: "Linux x86_64" });
  });

  it("keeps the draft-first destination through dock restoration and preserves the restored tab", async () => {
    configureStartupPreference({ reopenLastSession: true, openPrivateDraft: true });
    useSpaceWindowStore.setState({ identity: { key: "work", spaceId: "work" } });
    useWorkspaceStore.setState({ side: "work" });
    useWorkspaceStore.getState().openSurface(workspaceSurfaceFromRoute("/spaces/work/artifacts")!);
    const ui = render(
      <MemoryRouter initialEntries={["/"]}>
        <StartupCanvas />
      </MemoryRouter>,
    );
    await waitFor(() => expect(ui.getByTestId("location").textContent).toBe("/draft"));
    const views = allLayoutViews(useWorkspaceStore.getState().layout);
    expect(views.map((view) => view.route)).toEqual(
      expect.arrayContaining(["/draft", "/spaces/work/artifacts"]),
    );
    expect(views.filter((view) => view.route === "/draft")).toHaveLength(1);
  });

  it("keeps the rail, title bar and status controls connected while changing modes", async () => {
    useUserStore.setState({ accountId: "test-owner" });
    const ui = render(
      <MemoryRouter initialEntries={["/chats"]}>
        <WorkspaceCanvas />
        <LocationProbe />
      </MemoryRouter>,
    );
    const rail = ui.getByRole("toolbar", { name: "App navigation" });
    const status = ui.getByRole("status", { name: "Window bar" });
    expect(ui.queryByRole("button", { name: "Show floating terminal" })).toBeNull();
    expect(status.querySelector('[data-slot="status-bar-usage"]')).toBeTruthy();
    await act(async () => {
      invokeShortcutCommand("app.previous_mode");
    });
    expect(await ui.findByRole("button", { name: "Switch Space, Spaces" })).toBeTruthy();
    expect(ui.queryByRole("button", { name: "Show floating terminal" })).toBeNull();
    expect(status.querySelector('[data-slot="status-bar-usage"]')).toBeTruthy();
    fireEvent.click(ui.getByRole("button", { name: "Work" }));
    expect(ui.queryByRole("radio", { name: "Terminal" })).toBeNull();
    expect(ui.queryByRole("radio", { name: "Threads" })).toBeNull();
    expect(ui.queryByRole("button", { name: "Agents" })).toBeNull();
    expect(ui.queryByRole("button", { name: "Automations" })).toBeNull();
    expect(ui.queryByRole("button", { name: "Show floating terminal" })).toBeNull();
    expect(ui.getByTestId("location").textContent).toBe("/work");
    expect(ui.getByRole("toolbar", { name: "App navigation" })).toBe(rail);
    expect(ui.getByRole("status", { name: "Window bar" })).toBe(status);
    await act(async () => {
      invokeShortcutCommand("app.previous_mode");
    });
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

  it("has no tabs, and switches pages from the rail without losing one", () => {
    useUserStore.setState({ accountId: "test-owner" });
    const view = render(
      <MemoryRouter initialEntries={["/hub"]}>
        <LocationProbe />
        <WorkspaceCanvas />
      </MemoryRouter>,
    );
    expect(view.queryByRole("tablist", { name: "Open pages" })).toBeNull();
    expect(view.queryByRole("button", { name: "New tab" })).toBeNull();
    fireEvent.click(view.getByRole("button", { name: "Hub" }));
    const hub = allLayoutViews(useWorkspaceStore.getState().layout)[0]!;
    fireEvent.click(view.getByRole("button", { name: "Tasks" }));
    expect(view.getByTestId("location").textContent).toBe("/tasks");
    fireEvent.click(view.getByRole("button", { name: "Hub" }));
    expect(view.getByTestId("location").textContent).toBe("/hub");
    expect(allLayoutViews(useWorkspaceStore.getState().layout).map((item) => item.id)).toContain(
      hub.id,
    );
  });
});
