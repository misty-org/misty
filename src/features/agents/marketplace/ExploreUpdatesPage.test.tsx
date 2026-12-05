import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { NoticeViewport, TooltipProvider } from "@misty/ui";

const s = vi.hoisted(() => {
  const speechState = {
    error: "" as string,
    progress: {} as Record<string, unknown>,
    failures: {} as Record<string, string>,
    install: vi.fn(async (_id: string) => undefined),
  };
  const modelState = { models: [] as unknown[] | null, error: "" };
  return {
    speechState,
    modelState,
    apps: {} as Record<string, unknown>,
    appRows: [] as Array<{ app: Record<string, unknown>; from: string }>,
    downloads: { apps: [], speech: [], models: [] } as Record<string, unknown[]>,
    skills: { rows: [] as unknown[] | null, error: "", reload: vi.fn() },
    plugins: { rows: [] as unknown[], reload: vi.fn() },
    engines: { rows: [] as unknown[], settled: true },
    speech: [] as unknown[] | null,
    heldTools: 0,
    open: vi.fn(),
    installSkill: vi.fn(async () => undefined),
    installPlugin: vi.fn(async () => undefined),
    hubInstall: vi.fn(async () => undefined),
    updateEnginesWhenIdle: vi.fn(async () => undefined),
  };
});

vi.mock("./explore_updates", () => ({
  appProgress: (download: unknown) => (download ? { value: 0.5 } : undefined),
  useAppUpdates: () => ({ apps: s.apps, rows: s.appRows }),
  useDownloads: () => ({
    ...s.downloads,
    stateOf: () => ({ coming: undefined }),
    modelStateOf: () => ({ coming: undefined }),
  }),
  useEngineUpdates: () => s.engines,
  usePluginUpdates: () => s.plugins,
  useSkillUpdates: () => s.skills,
  useSpeechUpdates: () => s.speech,
}));
vi.mock("./ExploreHeld", () => ({
  HeldEngines: () => null,
  HeldSkills: () => null,
  HeldPlugins: () => null,
  HeldSpeech: () => null,
  NothingYet: () => <p>Nothing here yet</p>,
  SkillLogo: () => null,
}));
vi.mock("./ExploreTools", () => ({ HeldTools: () => null, useHeldToolCount: () => s.heldTools }));
vi.mock("./ExploreModels", () => ({ HeldModels: () => null, ModelLogo: () => null }));
vi.mock("./explore_models", () => ({ modelKind: (group: string) => `Model for ${group}` }));
vi.mock("./ExploreApps", () => ({
  AppItem: ({ app }: { app: { name: string } }) => <p>{`Tile ${app.name}`}</p>,
  AppLogo: () => null,
}));
vi.mock("./ExploreEngines", () => ({ EngineTile: () => null }));
vi.mock("./ExploreSpeechParts", () => ({
  pillProgress: (coming: unknown, downloading: boolean) =>
    coming ? { value: 0.3 } : downloading ? { value: 0 } : undefined,
}));
vi.mock("./ListingRows", () => ({ askToRun: vi.fn(), ListingLogo: () => null }));
vi.mock("./PluginMaker", () => ({ MakerTile: () => null, pluginMaker: () => ({}) }));
vi.mock("./explore_installs", () => ({
  installSkill: s.installSkill,
  installPlugin: s.installPlugin,
  useReadyEngines: () => [],
}));
vi.mock("./explore_view", () => ({
  useExploreNav: () => ({ open: s.open, go: vi.fn(), back: vi.fn(), close: vi.fn() }),
  useExploreQuery: () => "",
}));
vi.mock("@/features/engine-config/clis", () => ({
  updateEnginesWhenIdle: s.updateEnginesWhenIdle,
  useCliUpdateStates: () => ({}),
  versionText: (version: string) => `v${version}`,
}));
vi.mock("@/features/engine-config/skills", () => ({ skillsHubAPI: { install: s.hubInstall } }));
vi.mock("@/features/models", () => ({
  useModelStore: (select: (state: typeof s.modelState) => unknown) => select(s.modelState),
}));
vi.mock("@/features/voice", () => ({
  useSpeechModels: Object.assign(
    (select: (state: typeof s.speechState) => unknown) => select(s.speechState),
    { getState: () => s.speechState },
  ),
}));

import { InstalledPage } from "./ExploreUpdates";

const app = (id: string, over: Record<string, unknown> = {}) => ({
  id,
  name: `App ${id}`,
  version: "2.0",
  permissions: [] as string[],
  ...over,
});

const installedApps = (over: Record<string, unknown> = {}) => ({
  loaded: true,
  error: "",
  listed: [] as unknown[],
  versionOf: () => undefined,
  downloadOf: () => undefined,
  approvedOf: () => [] as string[],
  install: vi.fn(async () => undefined),
  reload: vi.fn(),
  ...over,
});

const show = () =>
  render(
    <TooltipProvider>
      <InstalledPage spaceId="space-1" />
      <NoticeViewport />
    </TooltipProvider>,
  );

beforeEach(() => {
  vi.clearAllMocks();
  s.apps = installedApps();
  s.appRows = [];
  s.downloads = { apps: [], speech: [], models: [] };
  s.skills = { rows: [], error: "", reload: vi.fn() };
  s.plugins = { rows: [], reload: vi.fn() };
  s.engines = { rows: [], settled: true };
  s.speech = [];
  s.heldTools = 0;
  s.speechState.error = "";
  s.speechState.failures = {};
  s.speechState.progress = {};
  s.modelState.models = [];
  s.modelState.error = "";
});
afterEach(cleanup);

it("says there is nothing here yet when nothing is installed or coming", () => {
  show();
  expect(screen.getByText("Nothing here yet")).toBeTruthy();
});

it("shows a skeleton while things load and offers to try again when both lists fail", () => {
  s.skills.rows = null;
  show();
  expect(screen.queryByText("Nothing here yet")).toBeNull();
  cleanup();
  s.apps = installedApps({ error: "Registry offline" });
  s.skills = { rows: [], error: "Skills offline", reload: vi.fn() };
  show();
  fireEvent.click(screen.getByRole("button", { name: "Try again" }));
  expect((s.apps as { reload: () => void }).reload).toHaveBeenCalled();
  expect(s.skills.reload).toHaveBeenCalled();
});

it("lists what is downloading and opens each one", () => {
  s.downloads = {
    apps: [app("dl", { name: "Drawer" })],
    speech: [{ id: "whisper", name: "Whisper", packageKey: "w" }],
    models: [{ id: "clip", name: "Clip", group: "pictures" }],
  };
  show();
  expect(screen.getByText("Downloading")).toBeTruthy();
  expect(screen.getByText("Model for pictures")).toBeTruthy();
  fireEvent.click(screen.getByRole("button", { name: "Drawer" }));
  expect(s.open).toHaveBeenCalledWith({ kind: "apps", id: "dl" });
  fireEvent.click(screen.getByRole("button", { name: "Whisper" }));
  expect(s.open).toHaveBeenCalledWith({ kind: "hearing", id: "whisper" });
  fireEvent.click(screen.getByRole("button", { name: "Clip" }));
  expect(s.open).toHaveBeenCalledWith({ kind: "model", id: "clip" });
});

it("updates each kind of thing and says when it is done or failed", async () => {
  const install = vi.fn(async () => undefined);
  s.apps = installedApps({ install, listed: [app("a"), app("kept")], versionOf: () => "1.0" });
  s.appRows = [{ app: app("a"), from: "1.0" }];
  s.engines = {
    rows: [
      {
        engine: { id: "claude", name: "Claude Code" },
        status: { localVersion: "1", latestVersion: "2" },
      },
    ],
    settled: true,
  };
  s.skills.rows = [
    {
      id: "s1",
      name: "Writer",
      entry: { id: "w" },
      targets: ["claude"],
      repoOwner: "acme",
      repoName: "skills",
    },
    {
      id: "s2",
      name: "Linter",
      description: "Lints",
      targets: [],
      repoOwner: "o",
      repoName: "r",
      key: "k",
      directory: "d",
    },
  ];
  s.plugins.rows = [{ id: "p1", name: "Toolkit" }];
  s.speech = [{ id: "whisper", name: "Whisper", packageKey: "w" }];
  show();
  expect(screen.getByText("6 ready")).toBeTruthy();
  expect(screen.getByText("Tile App kept")).toBeTruthy();
  expect(screen.getByText("From v1 to v2")).toBeTruthy();
  expect(screen.getByText("From acme/skills")).toBeTruthy();
  s.installPlugin.mockRejectedValueOnce(Object.assign(new Error("x"), { code: "conflict" }));
  s.speechState.install.mockImplementationOnce(async () => {
    s.speechState.failures = { whisper: "Checksum mismatch" };
  });
  fireEvent.click(screen.getByRole("button", { name: "Update all" }));
  await waitFor(() => expect(install).toHaveBeenCalledWith("a", "2.0", []));
  await waitFor(() => expect(s.updateEnginesWhenIdle).toHaveBeenCalledWith(["claude"]));
  expect(s.installSkill).toHaveBeenCalledWith({ id: "w" }, ["claude"]);
  expect(s.hubInstall).toHaveBeenCalledWith(
    expect.objectContaining({ key: "k", repoBranch: "main", directory: "d" }),
    ["claude", "codex"],
    false,
  );
  await waitFor(() =>
    expect(document.body.textContent).toContain(
      "ToolkitCouldn't update: it has changes of its own",
    ),
  );
  await waitFor(() => expect(document.body.textContent).toContain("Checksum mismatch"));
});

it("opens an app's page to approve new permissions instead of updating it", () => {
  const install = vi.fn();
  const asking = app("cam", { permissions: ["camera"] });
  s.apps = installedApps({ install, listed: [asking], versionOf: () => "1.0" });
  s.appRows = [{ app: asking, from: "1.0" }];
  show();
  fireEvent.click(screen.getByRole("button", { name: "Update" }));
  expect(s.open).toHaveBeenCalledWith({ kind: "apps", id: "cam" });
  expect(install).not.toHaveBeenCalled();
});

it("shows a download's progress in place of Update", () => {
  s.apps = installedApps({ listed: [app("a")], versionOf: () => "1.0", downloadOf: () => ({}) });
  s.appRows = [{ app: app("a"), from: "1.0" }];
  show();
  expect(screen.queryByRole("button", { name: "Update" })).toBeNull();
  expect(screen.getByLabelText("Downloading App a")).toBeTruthy();
});
