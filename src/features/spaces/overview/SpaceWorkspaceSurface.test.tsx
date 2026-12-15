import { act, cleanup, fireEvent, render, screen } from "@testing-library/react";
import { MemoryRouter } from "react-router-dom";
import { afterEach, expect, it, vi } from "vitest";
import type { WorkspaceView } from "@/features/app-windows/core";
import { NoticeViewport, resetNotices } from "@misty/ui";
import { SpaceWorkspaceSurface } from "./SpaceWorkspaceSurface";
const state = vi.hoisted(() => ({
  user: { id: "one" } as { id: string } | null,
  spaces: [{ id: "project", name: "Project" }] as { id: string; name: string }[],
  snapshotReady: true,
  error: null as string | null,
  load: vi.fn(),
  setViewingSpace: vi.fn(),
}));
vi.mock("@/features/account", () => ({ useAuth: () => ({ user: state.user }) }));
vi.mock("@/features/spaces/list/use_spaces_store", () => ({
  useSpacesStore: (select: (value: typeof state) => unknown) => select(state),
}));
vi.mock("./SpaceSectionView", () => ({
  SpaceSectionView: ({ section }: { section: string }) => (
    <input aria-label={`${section} draft`} defaultValue="kept draft" />
  ),
}));
vi.mock("@/features/spaces/components/SpacePageShortcuts", () => ({
  SpacePageShortcuts: () => <header aria-label="Space navigation" />,
}));
const create = vi.hoisted(() => vi.fn());
vi.mock("@/features/spaces/create/GlobalCreateSpaceDialog", () => ({
  GlobalCreateSpaceDialog: ({ children }: { children: (open: () => void) => unknown }) =>
    children(create),
}));
const tab = { id: "space-tab", route: "/spaces/project/social" } as WorkspaceView;
function mount(route = tab.route) {
  return render(
    <MemoryRouter initialEntries={[route]}>
      <SpaceWorkspaceSurface tab={{ ...tab, route }} />
      <NoticeViewport />
    </MemoryRouter>,
  );
}
afterEach(() => {
  cleanup();
  act(() => resetNotices());
  state.user = { id: "one" };
  state.snapshotReady = true;
  state.error = null;
  state.spaces = [{ id: "project", name: "Project" }];
  state.load.mockClear();
  create.mockClear();
});
it.each([
  ["/spaces/project", "tasks"],
  ["/spaces/project/hub", "tasks"],
  ["/spaces/project/core", "ai"],
  ["/spaces/project/orchestrator", "ai"],
])("opens %s in its current section", async (route, section) => {
  mount(route);
  expect(await screen.findByRole("textbox", { name: section + " draft" })).toBeTruthy();
});
it("keeps the page available without a pull tab, overlay, or Escape-to-close behavior", () => {
  const { container } = mount();
  const draft = screen.getByRole("textbox", { name: "social draft" });
  fireEvent.change(draft, { target: { value: "unfinished" } });
  fireEvent.keyDown(draft, { key: "Escape" });
  expect((draft as HTMLInputElement).value).toBe("unfinished");
  expect(screen.getByRole("textbox", { name: "social draft" })).toBeTruthy();
  expect(screen.queryByRole("button", { name: /Space navigation|Close Space sheet/ })).toBeNull();
  expect(container.querySelector('header[aria-label="Space navigation"]')).not.toBeNull();
  expect(container.querySelector("[inert]")).toBeNull();
});
it("shows nothing signed out, where the window shows only the sign-in pages", () => {
  state.user = null;
  mount();
  expect(screen.queryByRole("button", { name: "Sign in" })).toBeNull();
  expect(screen.queryByRole("textbox")).toBeNull();
});
it("shows the load failure and lets users retry a failed snapshot", async () => {
  state.snapshotReady = false;
  state.error = "Offline";
  mount();
  expect(screen.getByRole("alert").textContent).toContain("Spaces could not be loaded");
  fireEvent.click(screen.getByRole("button", { name: "Try again" }));
  expect(state.load).toHaveBeenCalledWith({ force: true });
});
it("offers someone with no Space a new one or an invite to join", () => {
  state.spaces = [];
  mount("/spaces");
  expect(screen.getByText("No Spaces yet")).toBeTruthy();
  expect(screen.getByRole("button", { name: "Join with an invite" })).toBeTruthy();
  fireEvent.click(screen.getByRole("button", { name: "New Space" }));
  expect(create).toHaveBeenCalled();
});
