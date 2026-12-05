import { cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { readFileSync } from "node:fs";
import { MemoryRouter } from "react-router-dom";
import { afterEach, beforeAll, beforeEach, describe, expect, it, vi } from "vitest";
import { NoticeViewport, TooltipProvider } from "@misty/ui";
import type { ExploreCatalogApp } from "./explore_apps";

type Call = { command: string; args?: Record<string, unknown> };
const calls: Call[] = [];
const unknown = new Set<string>();

const root = JSON.parse(readFileSync("src/shared/registry/index.min.json", "utf8"));
const shards: Record<string, string> = JSON.parse(
  readFileSync("src/shared/registry/shards.json", "utf8"),
);
const section = (name: string) => JSON.parse(shards[root.sections[name].path]).data;
const top = (kind: string) => JSON.parse(shards[root.listings[kind].top.path]);

const tool = (over: Record<string, unknown>) => ({
  id: "gh",
  name: "GitHub CLI",
  maker: "GitHub",
  source: "https://github.com/cli/cli",
  license: "MIT",
  description: "GitHub from the command line",
  installed: true,
  version: "2.0.0",
  latest: "2.1.0",
  update: true,
  installing: false,
  size: 40_000_000,
  path: "/bin/gh",
  foundElsewhere: null,
  ...over,
});

const model = (over: Record<string, unknown>) => ({
  id: "text-small",
  group: "text",
  name: "Small text",
  maker: "Acme",
  source: "https://acme.test/model",
  license: "Apache-2.0",
  description: "Finds notes by meaning",
  languages: ["en"],
  diskMb: 90,
  memoryMb: 200,
  installed: true,
  inUse: true,
  ...over,
});

const hearing = (over: Record<string, unknown>) => ({
  id: "whisper-small",
  name: "Whisper small",
  maker: "OpenAI",
  source: "https://github.com/openai/whisper",
  license: "MIT",
  languages: ["en"],
  package: { url: "https://x.test/w.tar", sha256: "abc", size: 100_000_000 },
  disk_mb: 100,
  memory_mb: 300,
  installed: true,
  outdated: false,
  packageKey: "whisper-small",
  description: "Hears English",
  detects_language: true,
  family: "whisper",
  accuracy: 2,
  speed: 2,
  words: true,
  ...over,
});

const state = {
  tools: [] as unknown[],
  models: [] as unknown[],
  hearing: [] as unknown[],
  cli: {} as Record<string, unknown>,
  skills: [] as unknown[],
  skillUpdates: {} as Record<string, unknown>,
};

function answer(command: string, args?: Record<string, unknown>): unknown {
  calls.push({ command, args });
  switch (command) {
    case "registry_top":
      return top(String(args?.kind));
    case "registry_category":
      return top(String(args?.kind));
    case "registry_find":
      return [];
    case "engines_list":
      return [];
    case "engine_skills_query":
      return args?.mode === "updates"
        ? { updates: state.skillUpdates }
        : { targets: [], skills: state.skills, generatedAt: 0 };
    case "engine_skills_mutate":
      return { ok: true };
    case "engine_mcp_inventory":
      return { engines: [], collectedAt: 0 };
    case "registry_installs":
      return [];
    case "direct_apps_list":
      return [];
    case "tools_list":
      return state.tools;
    case "tool_install":
    case "tool_remove":
      return "";
    case "models_list":
      return state.models;
    case "models_use":
    case "models_install":
    case "models_remove":
      return null;
    case "speech_catalog":
      return {
        hearing: state.hearing,
        supportInstalled: true,
        machine: { memoryMb: 16000, cores: 8, appleSilicon: true, diskFreeMb: 100000 },
        installing: [],
      };
    case "speech_install":
      return null;
    case "engine_cli_status":
      return (
        state.cli[String(args?.engine)] ?? {
          engine: args?.engine,
          installed: false,
          localVersion: null,
          latestVersion: null,
          updateAvailable: false,
          updateKind: null,
        }
      );
    case "engine_cli_signed_in":
      return { signedIn: false };
    case "settings_session_state":
      return null;
    case "engine_cli_update":
      return { ok: true };
    case "engine_cli_update_when_idle":
      return null;
    case "engine_cli_update_states":
      return [];
    default:
      unknown.add(command);
      return null;
  }
}

vi.mock("@/shared/platform/native_invoke", () => ({
  invoke: vi.fn(async (command: string, args?: Record<string, unknown>) => answer(command, args)),
}));
vi.mock("@/shared/platform/tauri", () => import("@/tests/mocks/tauri_host"));
vi.mock("@tauri-apps/api/webview", () => ({
  getCurrentWebview: () => ({ listen: async () => () => undefined }),
}));
vi.mock("@tauri-apps/api/event", () => ({ listen: async () => () => undefined }));
vi.mock("@/shared/platform/open_external_link", () => ({ openExternalLink: vi.fn() }));

const { useRegistry } = await import("@/native/registry");
const { provideExploreApps } = await import("./explore_apps");
const { useToolStore } = await import("@/features/tools");
const { useModelStore } = await import("@/features/models");
const { useSpeechModels } = await import("@/features/voice");
const { clearCachedResources } = await import("@/api/cache/cached_resource");
const { ExplorePage } = await import("./ExplorePage");

const apps = section("apps") as ExploreCatalogApp[];
const installedApps = {
  versions: {} as Record<string, string | undefined>,
};

beforeAll(() => {
  useRegistry.setState({
    categories: section("categories"),
    apps,
    engines: section("engines"),
    speech: section("speech"),
    ignore: section("ignore"),
    listings: root.listings,
    published_at: "",
  });
  provideExploreApps({
    catalogLogoUrl: (app) => app.logo,
    useExploreInstalledApps: () => ({
      listed: apps,
      loaded: true,
      error: "",
      reload: () => undefined,
      versionOf: (id: string) => installedApps.versions[id],
      approvedOf: (id: string) => apps.find((app) => app.id === id)?.permissions ?? [],
      downloadOf: () => undefined,
      install: async (appId: string) => calls.push({ command: "app_install", args: { appId } }),
      remove: async () => undefined,
      open: () => undefined,
      permissionLine: (permission: string) => permission,
    }),
  });
});

beforeEach(() => {
  state.tools = [];
  state.models = [];
  state.hearing = [];
  state.cli = {};
  state.skills = [];
  state.skillUpdates = {};
  installedApps.versions = {};
  useToolStore.setState({ tools: null, progress: {}, failures: {} } as never);
  useModelStore.setState({ models: null, error: "", progress: {}, failures: {} } as never);
  useSpeechModels.setState({ catalog: null, error: "", progress: {}, failures: {} } as never);
});

afterEach(() => {
  cleanup();
  clearCachedResources();
  calls.length = 0;
});

function show(tab: string) {
  return render(
    <TooltipProvider>
      <MemoryRouter initialEntries={[`/spaces/space-1/explore?tab=${tab}`]}>
        <ExplorePage spaceId="space-1" />
      </MemoryRouter>
      <NoticeViewport />
    </TooltipProvider>,
  );
}

describe("Explore's Installed page", () => {
  it("says nothing is here yet when nothing is installed", async () => {
    show("mine");
    await waitFor(() => expect(screen.queryByRole("region", { name: "Updates" })).toBeNull());
    await waitFor(() => expect(calls.some((call) => call.command === "speech_catalog")).toBe(true));
    expect(await screen.findByText("Nothing here yet")).toBeTruthy();
  });

  it("lists updates for an app, a tool, a hearing model and a model, and updates one", async () => {
    const app = apps[0]!;
    installedApps.versions = { [app.id]: "0.0.1" };
    state.tools = [tool({})];
    state.models = [model({})];
    state.hearing = [hearing({ outdated: true })];
    show("mine");
    const updates = await screen.findByRole("region", { name: "Updates" }, { timeout: 4000 });
    expect(within(updates).getByText(app.name)).toBeTruthy();
    expect(within(updates).getByText(`From 0.0.1 to ${app.version}`)).toBeTruthy();
    expect(within(updates).getByText("Whisper small")).toBeTruthy();
    fireEvent.click(within(updates).getAllByRole("button", { name: "Update" })[0]!);
    await waitFor(() =>
      expect(
        calls.some((call) => call.command === "app_install" || call.command === "speech_install"),
      ).toBe(true),
    );
    expect(await screen.findByText("Small text")).toBeTruthy();
    expect(await screen.findByText("GitHub CLI")).toBeTruthy();
  });

  it("updates everything at once", async () => {
    const [first, second] = apps;
    installedApps.versions = { [first!.id]: "0.0.1", [second!.id]: "0.0.1" };
    show("mine");
    const updates = await screen.findByRole("region", { name: "Updates" }, { timeout: 4000 });
    fireEvent.click(within(updates).getByRole("button", { name: "Update all" }));
    await waitFor(() =>
      expect(
        calls.filter((call) => call.command === "app_install").map((call) => call.args?.appId),
      ).toEqual(expect.arrayContaining([first!.id, second!.id])),
    );
  });

  it("shows apps already on this computer", async () => {
    const app = apps[0]!;
    installedApps.versions = { [app.id]: app.version };
    show("mine");
    const here = await screen.findByRole("region", { name: "Apps" }, { timeout: 4000 });
    expect(within(here).getByText(app.name)).toBeTruthy();
  });

  it("removes a skill from every engine after asking", async () => {
    state.skills = [
      {
        id: "sk1",
        key: "tester",
        name: "Tester",
        description: "Checks things",
        directory: "tester",
        readmeUrl: null,
        repoOwner: "acme",
        repoName: "skills",
        repoBranch: "main",
        installedAt: 1,
        managed: true,
        sourceKind: "github",
        readonly: false,
        targets: ["claude"],
        targetStates: {},
      },
    ];
    state.skillUpdates = { sk1: { sha: "new" } };
    show("mine");
    const held = await screen.findByRole("region", { name: "Skills" }, { timeout: 4000 });
    fireEvent.click(within(held).getByRole("button", { name: "Uninstall" }));
    const ask = await screen.findByRole("alertdialog", { name: "Uninstall Tester?" });
    fireEvent.click(within(ask).getByRole("button", { name: "Uninstall" }));
    await waitFor(() =>
      expect(calls).toContainEqual({
        command: "engine_skills_mutate",
        args: { action: "uninstall", payload: { id: "sk1" } },
      }),
    );
    const updates = screen.getByRole("region", { name: "Updates" });
    expect(within(updates).getByText("From acme/skills")).toBeTruthy();
  });

  it("offers an engine's update and lists the engines on this computer", async () => {
    const engine = (section("engines") as Array<{ id: string; name: string }>)[1]!;
    state.cli = {
      [engine.id]: {
        engine: engine.id,
        installed: true,
        localVersion: "1.0.0",
        latestVersion: "1.2.0",
        updateAvailable: true,
        updateKind: "npm",
      },
    };
    show("mine");
    const updates = await screen.findByRole("region", { name: "Updates" }, { timeout: 4000 });
    expect(within(updates).getByText(engine.name)).toBeTruthy();
    expect(within(updates).getByText(/From .*1\.0\.0 to .*1\.2\.0/)).toBeTruthy();
    expect(await screen.findByRole("region", { name: "Engines" })).toBeTruthy();
  });
});

describe("Explore's engines, models and speech pages", () => {
  it("lists the registry's engines as cards and opens one's sheet", async () => {
    show("engines");
    const engines = section("engines") as Array<{ id: string; name: string }>;
    const name = engines[0]!.name;
    fireEvent.click(await screen.findByRole("button", { name }, { timeout: 4000 }));
    expect(await screen.findByRole("dialog", { name })).toBeTruthy();
  });

  it("lists models by what they are for and turns one on", async () => {
    state.models = [
      model({}),
      model({ id: "text-big", name: "Big text", inUse: false }),
      model({
        id: "pic",
        group: "picture",
        name: "Pictures model",
        installed: false,
        inUse: false,
      }),
    ];
    show("models");
    expect(await screen.findByText("Small text", undefined, { timeout: 4000 })).toBeTruthy();
    expect(screen.getByText("Pictures model")).toBeTruthy();
    fireEvent.click(screen.getByRole("button", { name: "Use" }));
    await waitFor(() =>
      expect(calls).toContainEqual({
        command: "models_use",
        args: { group: "text", id: "text-big" },
      }),
    );
    fireEvent.click(screen.getByRole("button", { name: "Get" }));
    await waitFor(() =>
      expect(calls).toContainEqual({ command: "models_install", args: { id: "pic" } }),
    );
  });

  it("opens a model's sheet and stops using it", async () => {
    state.models = [model({})];
    show("models");
    fireEvent.click(await screen.findByRole("button", { name: "Small text" }, { timeout: 4000 }));
    const sheet = await screen.findByRole("dialog", { name: "Small text" });
    fireEvent.click(within(sheet).getByRole("button", { name: "Stop using" }));
    await waitFor(() =>
      expect(calls).toContainEqual({ command: "models_use", args: { group: "text", id: null } }),
    );
  });

  it("lists hearing models with the one in use", async () => {
    state.hearing = [
      hearing({}),
      hearing({ id: "other", name: "Other ear", installed: false, packageKey: "other" }),
    ];
    show("speech");
    expect(await screen.findByText("Whisper small", undefined, { timeout: 4000 })).toBeTruthy();
    expect(screen.getByText("Other ear")).toBeTruthy();
  });

  it("answers every native call the pages make", () => {
    expect([...unknown]).toEqual([]);
  });
});

describe("Explore's apps", () => {
  it("asks before getting an app and installs it once allowed", async () => {
    const app = apps[0]!;
    show("apps");
    const cover = await screen.findByRole("button", { name: app.name }, { timeout: 4000 });
    fireEvent.click(
      within(cover.parentElement as HTMLElement).getByRole("button", { name: "Get" }),
    );
    const ask = await screen.findByRole("dialog", { name: `What ${app.name} can do` });
    fireEvent.click(within(ask).getByRole("button", { name: "Allow" }));
    await waitFor(() =>
      expect(calls).toContainEqual({ command: "app_install", args: { appId: app.id } }),
    );
  });

  it("opens an app's sheet with its facts, and removes an app on this computer after asking", async () => {
    const app = apps[0]!;
    installedApps.versions = { [app.id]: "0.0.1" };
    show("apps");
    fireEvent.click(await screen.findByRole("button", { name: app.name }, { timeout: 4000 }));
    const sheet = await screen.findByRole("dialog", { name: app.name });
    expect(within(sheet).getByText("Version 0.0.1")).toBeTruthy();
    expect(within(sheet).getByText(`${app.version} is out`)).toBeTruthy();
    expect(within(sheet).getByRole("region", { name: "Information" })).toBeTruthy();
    fireEvent.click(within(sheet).getByRole("button", { name: /^Uninstall/ }));
    expect(await screen.findByRole("alertdialog")).toBeTruthy();
  });
});
