import { cleanup, fireEvent, render, renderHook, screen } from "@testing-library/react";
import { afterEach, expect, it, vi } from "vitest";
import { SidebarPlaces } from "./SidebarPlaces";
import { useSearchPlaces } from "./search/search_places";
import { openSidebarRoute, openWorkspaceRoute } from "./space_navigation";
import { personalChannelRoute } from "./use_space_landing";

vi.mock("@/features/spaces", () => ({
  useWindowSpace: () => ({ id: "mine", is_personal: true }),
  preloadSpaceSection: vi.fn(() => Promise.resolve()),
  spaceTasksPath: (id: string) => `/spaces/${id}/tasks`,
  spaceArtifactsPath: (id: string) => `/spaces/${id}/artifacts`,
}));
vi.mock("@/features/spaces/artifacts", () => ({ loadSpaceArtifacts: vi.fn() }));
vi.mock("@/features/app-windows", () => ({}));
vi.mock("@/features/agents", () => ({}));
vi.mock("@/features/shortcuts", () => ({
  useShortcutHandler: () => {},
  useShortcutLabel: () => "",
}));
vi.mock("./SpaceNavigator", () => ({ useFocusedRoute: () => "/home" }));
vi.mock("./space_navigation", () => ({ openSidebarRoute: vi.fn(), openWorkspaceRoute: vi.fn() }));

afterEach(cleanup);

it("shows Library in Space navigation and omits retired Hub, Projects, and Agents rows", () => {
  const open = vi.fn();
  render(<SidebarPlaces onOpen={open} />);
  expect(screen.queryByRole("button", { name: "Hub" })).toBeNull();
  expect(screen.queryByRole("button", { name: "Projects" })).toBeNull();
  expect(screen.queryByRole("button", { name: "Agents" })).toBeNull();
  expect(screen.queryByRole("button", { name: "Inbox" })).toBeNull();
  for (const modifiers of [
    { ctrlKey: false, metaKey: false },
    { ctrlKey: true, metaKey: false },
    { ctrlKey: false, metaKey: true },
  ]) {
    fireEvent.click(screen.getByRole("button", { name: "Library" }), modifiers);
    expect(openSidebarRoute).toHaveBeenLastCalledWith(
      "/spaces/mine/artifacts",
      open,
      expect.objectContaining(modifiers),
    );
  }
  const { result } = renderHook(() => useSearchPlaces(open));
  expect(result.current.map((place) => place.id)).toEqual([
    "projects",
    "artifacts",
    "agents",
    "agent-threads",
    "workflows",
    "automations",
    "automation-runs",
  ]);
  for (const [id, route] of [
    ["agent-threads", "agent-threads"],
    ["workflows", "automations?view=workflows"],
    ["automations", "automations"],
    ["automation-runs", "automations?view=runs"],
  ]) {
    result.current.find((place) => place.id === id)?.open();
    expect(openWorkspaceRoute).toHaveBeenLastCalledWith("/spaces/mine/" + route, open);
  }
});

it("keeps personal assistant and project tabs when clearing legacy channels", () => {
  for (const section of ["ai", "tasks"])
    expect(personalChannelRoute("mine", "/spaces/mine/" + section)).toBe(false);
  expect(personalChannelRoute("mine", "/spaces/mine/chat")).toBe(true);
});
