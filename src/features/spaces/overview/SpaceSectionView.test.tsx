import { act, fireEvent, render, screen, cleanup } from "@testing-library/react";
import { MemoryRouter } from "react-router-dom";
import { afterEach, expect, it, vi } from "vitest";
import { SpaceSectionView, preloadSpaceSection } from "./SpaceSectionView";
const state = vi.hoisted(() => ({
  spaces: [{ id: "family", name: "Family", role: "member" }] as {
    id: string;
    name: string;
    role: string;
  }[],
  snapshotReady: true,
  loading: false,
  error: null as string | null,
  load: vi.fn(),
  loadSpace: vi.fn(),
}));
const auth = vi.hoisted(() => ({ transitioning: false }));
vi.mock("@/features/account", () => ({
  useAuth: () => ({ user: { id: "one" }, accounts: [], transitioning: auth.transitioning }),
}));
vi.mock("@/features/spaces/list/use_spaces_store", () => ({
  useSpacesStore: Object.assign((selector: (value: typeof state) => unknown) => selector(state), {
    getState: () => state,
  }),
}));
vi.mock("@/features/spaces/tasks/TasksPage", () => ({
  TasksPage: ({ spaceId }: { spaceId: string }) => <div>Projects in {spaceId}</div>,
}));
vi.mock("@/features/spaces/artifacts/ArtifactsPage", () => ({
  ArtifactsPage: ({ spaceId }: { spaceId: string }) => <div>Artifacts in {spaceId}</div>,
}));
vi.mock("@/features/spaces/apps/SpaceAppPage", () => ({
  SpaceAppPage: ({ appId }: { appId: string }) => <div>App {appId} in family</div>,
}));
vi.mock("@/features/agents", () => ({
  loadExplorePage: async () => ({
    ExplorePage: ({ spaceId }: { spaceId: string }) => <div>Explore in {spaceId}</div>,
  }),
}));
vi.mock("@/features/spaces/apps/app_calls", () => ({
  voiceChannelPage: {
    get:
      () =>
      ({ channelId }: { channelId: string }) => <div>Voice {channelId} in family</div>,
  },
}));
vi.mock("@/features/spaces/file-manager/FilesPage", () => ({
  FilesPage: () => <div>Files in family</div>,
}));
vi.mock("@/features/spaces/chat/SpaceChatEntry", () => ({
  SpaceChatEntry: ({ spaceId }: { spaceId: string }) => <div>Chat in {spaceId}</div>,
}));
afterEach(() => {
  cleanup();
  state.spaces = [{ id: "family", name: "Family", role: "member" }];
  state.snapshotReady = true;
  state.loading = false;
  state.error = null;
  state.load.mockReset();
  state.loadSpace.mockReset();
  auth.transitioning = false;
});
it.each([
  ["home", "Chat"],
  ["settings", "Chat"],
  ["chat", "Chat"],
  ["files", "Files"],
  ["social", "Chat"],
  ["tasks", "Projects"],
  ["artifacts", "Artifacts"],
  ["explore", "Explore"],
])("opens %s as %s directly without an installed app", async (section, label) => {
  render(
    <MemoryRouter
      initialEntries={[`/spaces/family/${section === "social" ? "social/misty" : section}`]}
    >
      <SpaceSectionView spaceId="family" section={section} />
    </MemoryRouter>,
  );
  expect(
    await screen.findByText(new RegExp(`${label} in family`), {}, { timeout: 5000 }),
  ).toBeTruthy();
});

it("says a removed view isn't available", async () => {
  render(
    <MemoryRouter initialEntries={["/spaces/family/notes"]}>
      <SpaceSectionView spaceId="family" section="notes" />
    </MemoryRouter>,
  );
  expect(await screen.findByText("This Space view isn’t available")).toBeTruthy();
});

it("opens an app and a voice channel by their id", async () => {
  render(
    <MemoryRouter>
      <SpaceSectionView spaceId="family" section="app" itemId="draw" />
    </MemoryRouter>,
  );
  expect(await screen.findByText("App draw in family", {}, { timeout: 5000 })).toBeTruthy();
  cleanup();
  render(
    <MemoryRouter>
      <SpaceSectionView spaceId="family" section="voice" itemId="lounge" />
    </MemoryRouter>,
  );
  expect(await screen.findByText("Voice lounge in family", {}, { timeout: 5000 })).toBeTruthy();
});

it("loads the Space it opens", () => {
  render(
    <MemoryRouter>
      <SpaceSectionView spaceId="family" section="chat" />
    </MemoryRouter>,
  );
  expect(state.loadSpace).toHaveBeenCalledWith("family");
});

it("says a Space the person can't reach isn't available", () => {
  state.spaces = [];
  render(
    <MemoryRouter>
      <SpaceSectionView spaceId="gone" section="chat" />
    </MemoryRouter>,
  );
  expect(screen.getByText("This Space isn’t available")).toBeTruthy();
});

it("offers Try again when Spaces couldn't load, then loads the Space", async () => {
  state.snapshotReady = false;
  state.error = "down";
  state.load.mockImplementation(async () => {
    state.snapshotReady = true;
  });
  render(
    <MemoryRouter>
      <SpaceSectionView spaceId="family" section="chat" />
    </MemoryRouter>,
  );
  state.loadSpace.mockClear();
  await act(async () => {
    fireEvent.click(screen.getByRole("button", { name: "Try again" }));
  });
  expect(state.load).toHaveBeenCalledWith({ force: true });
  expect(state.loadSpace).toHaveBeenCalledWith("family");
});

it("waits quietly while accounts switch or the Space is still loading", () => {
  auth.transitioning = true;
  render(
    <MemoryRouter>
      <SpaceSectionView spaceId="family" section="chat" />
    </MemoryRouter>,
  );
  expect(screen.queryByText(/Chat in/)).toBeNull();
  cleanup();
  auth.transitioning = false;
  state.spaces = [];
  state.loading = true;
  render(
    <MemoryRouter>
      <SpaceSectionView spaceId="family" section="tasks" />
    </MemoryRouter>,
  );
  expect(screen.queryByText("This Space isn’t available")).toBeNull();
});

it("loads a section's code ahead of opening it", async () => {
  for (const section of ["home", "explore", "tasks", "artifacts", "app", "voice", "other"])
    await expect(preloadSpaceSection(section)).resolves.toBeUndefined();
});
