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
  loading: false,
  error: "",
  channels: [] as { kind: string; agent_id: string; space_id: string }[],
  projects: [] as Record<string, unknown>[],
  byProjectId: {} as Record<string, string>,
  open: vi.fn(),
  settings: vi.fn(),
  progress: {} as Record<string, unknown>,
}));
vi.mock("@/features/agents", () => ({
  usePersonalAgentsStore: (select: (v: unknown) => unknown) =>
    select({ accountId: "me", loading: world.loading, error: world.error }),
  NewAgentDialogOpen: ({ open, spaceId }: { open: boolean; spaceId: string }) =>
    open ? <span>{"Create in " + spaceId}</span> : null,
  ProjectSessionImport: ({ access }: { access: { name: string } }) => (
    <span>{"Import for " + access.name}</span>
  ),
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
  useSpaceConversationList: () => ({ data: world.channels }),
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
  world.loading = false;
  world.error = "";
  world.channels = [];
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
const slot = (slot: "checklist" | "bots") => <WorkbenchOnboarding slot={slot} onOpen={vi.fn()} />;
it("waits for the current agent catalog and never pitches a channel with an existing bot", () => {
  world.loading = true;
  const { rerender } = render(slot("bots"));
  expect(screen.queryByText("New bot")).toBeNull();
  world.loading = false;
  world.error = "Unavailable";
  rerender(slot("bots"));
  expect(screen.queryByText("New bot")).toBeNull();
  world.error = "";
  world.account = "other";
  rerender(slot("bots"));
  expect(screen.queryByText("New bot")).toBeNull();
  world.account = "me";
  world.channels = [{ space_id: "one", kind: "agent", agent_id: "existing" }];
  rerender(slot("bots"));
  expect(screen.queryByText("New bot")).toBeNull();
  world.channels = [];
  rerender(slot("bots"));
  fireEvent.click(screen.getByText("New bot"));
  expect(screen.getByText("Create in one")).toBeTruthy();
});
it("remembers a dismissal only for the current profile and Space", () => {
  world.space = "two";
  const { rerender } = render(slot("bots"));
  fireEvent.click(screen.getByText("Skip"));
  expect(screen.queryByText("New bot")).toBeNull();
  world.profile = "new";
  rerender(slot("bots"));
  expect(screen.getByText("Your AI teammate")).toBeTruthy();
  world.profile = "first";
  rerender(slot("bots"));
  expect(screen.queryByText("New bot")).toBeNull();
  world.space = "another";
  rerender(slot("bots"));
  expect(screen.getByText("New bot")).toBeTruthy();
});
it("opens the real settings destination only on click and separates checklist and bot visibility", async () => {
  world.space = "steps";
  const { rerender } = render(slot("checklist"));
  expect(world.settings).not.toHaveBeenCalled();
  fireEvent.click(screen.getByText("Onboarding checklist"));
  fireEvent.click(await screen.findByText("Review notifications"));
  expect(world.settings).toHaveBeenCalledWith("notifications");
  fireEvent.click(screen.getByText("Hide"));
  expect(screen.queryByText("Onboarding checklist")).toBeNull();
  rerender(slot("bots"));
  expect(screen.getByText("New bot")).toBeTruthy();
});
it("shows the Import CLI sessions step only for owned Personal Spaces with a linked checkout", async () => {
  world.space = "personal-import";
  world.personal = false;
  world.projects = [
    {
      id: "p1",
      name: "Notes",
      space_id: "personal-import",
      owner_user_id: "me",
      revision: 1,
      repository_url: "git@github.com:owner/notes.git",
    },
  ];
  world.byProjectId = { p1: "/work/notes" };
  const { rerender } = render(slot("checklist"));
  fireEvent.click(screen.getByText("Onboarding checklist"));
  expect(screen.queryByText("Import CLI sessions")).toBeNull();

  world.personal = true;
  rerender(slot("checklist"));
  fireEvent.click(await screen.findByText("Import CLI sessions"));
  fireEvent.click(await screen.findByText("Import sessions"));
  expect(await screen.findByText("Import for Notes")).toBeTruthy();
});
