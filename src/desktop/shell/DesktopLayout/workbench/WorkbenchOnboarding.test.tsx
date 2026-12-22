import { cleanup, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { WorkbenchOnboarding } from "./WorkbenchOnboarding";
const world = vi.hoisted(() => ({
  space: "one",
  profile: "first",
  account: "me",
  windowId: "win-1",
  personal: false,
  ready: true,
  projects: [] as Record<string, unknown>[],
  byProjectId: {} as Record<string, string>,
  open: vi.fn(),
  settings: vi.fn(),
  progress: {} as Record<string, unknown>,
}));
vi.mock("@/features/app-windows", () => ({
  useWorkspaceStore: (select: (v: unknown) => unknown) => select({ layout: {} }),
  activeLayoutView: () => null,
  desktopPageFromRoute: () => null,
  currentProfile: () => ({ id: world.profile }),
  currentWindowId: () => world.windowId,
  spaceWindow: () => ({ spaceId: world.space }),
  useSpaceWindowStore: (select: (v: unknown) => unknown) =>
    select({ identity: { spaceId: world.space } }),
}));
vi.mock("@/features/settings", () => ({
  openSettings: world.settings,
  useSettingsStore: () => "",
}));
vi.mock("@/features/spaces", () => ({
  useWindowSpace: () => ({
    id: world.space,
    is_personal: world.personal,
    owner_user_id: world.account,
  }),
  useSpacesStore: {
    getState: () => ({
      snapshotReady: true,
      referenceOnly: false,
      spaces: [{ id: world.space, is_personal: world.personal, owner_user_id: world.account }],
    }),
  },
  useProjectListResource: () => ({ data: world.projects }),
  useProjectRepositoryStore: Object.assign(
    () => ({ generation: 1, byProjectId: world.byProjectId, owns: () => true }),
    {
      getState: () => ({ generation: 1, byProjectId: world.byProjectId, owns: () => true }),
    },
  ),
  spaceTasksPath: () => "/projects",
}));
vi.mock("@/shared/lib/message_notices", () => ({ useMessageNotices: () => true }));
vi.mock("@/shared/platform/tauri", () => ({ hasTauriInternals: () => true }));
vi.mock("@/shared/lib/device_setting", async () => {
  const { create } = await import("zustand");
  return {
    createDeviceSetting: () =>
      create<{
        loaded: boolean;
        value: typeof world.progress;
        set(fn: (state: typeof world.progress) => typeof world.progress): void;
      }>((set) => ({
        loaded: true,
        value: world.progress,
        set: (change) => set((state) => ({ value: change(state.value) })),
      })),
  };
});
vi.mock("@/desktop/shell/DesktopLayout/shell_modes", () => ({
  useNavigationOwner: () => ({
    account: world.account,
    profile: world.profile,
    windowId: world.windowId,
  }),
  localPagePath: (id: string, page: string) => "/spaces/" + id + "/" + page,
}));
vi.mock("@/desktop/shell/DesktopLayout/space_navigation", () => ({ openSidebarRoute: world.open }));
beforeEach(() => {
  world.projects = [];
  world.byProjectId = {};
  world.personal = false;
  world.account = "me";
  world.profile = "first";
  world.space = "one";
});
afterEach(() => {
  cleanup();
  vi.clearAllMocks();
});
const checklist = () => <WorkbenchOnboarding onOpen={vi.fn()} />;
it("opens the real settings destination only on click and hides the checklist", async () => {
  world.space = "steps";
  render(checklist());
  expect(world.settings).not.toHaveBeenCalled();
  fireEvent.click(screen.getByText("Onboarding checklist"));
  fireEvent.click(await screen.findByText("Review notifications"));
  expect(world.settings).toHaveBeenCalledWith("notifications");
  fireEvent.click(screen.getByText("Hide"));
  expect(screen.queryByText("Onboarding checklist")).toBeNull();
});
it("remembers hiding only for the current profile and Space", () => {
  world.space = "two";
  const { rerender } = render(checklist());
  fireEvent.click(screen.getByText("Onboarding checklist"));
  fireEvent.click(screen.getByText("Hide"));
  world.profile = "new";
  rerender(checklist());
  expect(screen.getByText("Onboarding checklist")).toBeTruthy();
  world.profile = "first";
  rerender(checklist());
  expect(screen.queryByText("Onboarding checklist")).toBeNull();
});
