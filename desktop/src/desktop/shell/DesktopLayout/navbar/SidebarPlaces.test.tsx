import { cleanup, fireEvent, render, renderHook, screen } from "@testing-library/react";
import { afterEach, expect, it, vi } from "vitest";
import { SidebarPlaces } from "./SidebarPlaces";
import { useSearchPlaces } from "@/desktop/shell/DesktopLayout/search/searchPlaces";
import { openSidebarRoute, openWorkspaceRoute } from "./spaceNavigation";

vi.mock("@/features/spaces", () => ({
  useWindowSpace: () => ({ id: "mine" }),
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
vi.mock("./SpaceNavigator", () => ({ useFocusedRoute: () => "/build" }));
vi.mock("./spaceNavigation", () => ({ openSidebarRoute: vi.fn(), openWorkspaceRoute: vi.fn() }));

afterEach(cleanup);

it("shows Library in Space navigation and omits retired Hub, Projects, and Agents rows", () => {
  const open = vi.fn();
  render(<SidebarPlaces onOpen={open} />);
  expect(screen.queryByRole("button", { name: "Hub" })).toBeNull();
  expect(screen.queryByRole("button", { name: "Projects" })).toBeNull();
  expect(screen.queryByRole("button", { name: "Agents" })).toBeNull();
  expect(screen.queryByRole("button", { name: "Inbox" })).toBeNull();
  fireEvent.click(screen.getByRole("button", { name: "Library" }));
  expect(openSidebarRoute).toHaveBeenLastCalledWith("/spaces/mine/artifacts", open);
  const { result } = renderHook(() => useSearchPlaces(open));
  expect(result.current.map((place) => place.id)).toEqual([
    "build",
    "tasks",
    "automations",
    "browser",
    "files",
    "calendar",
    "social",
    "artifacts",
    "hub",
    "inbox",
    "settings",
  ]);
  result.current.find((place) => place.id === "artifacts")?.open();
  expect(openWorkspaceRoute).toHaveBeenLastCalledWith("/spaces/mine/artifacts", open);
});
