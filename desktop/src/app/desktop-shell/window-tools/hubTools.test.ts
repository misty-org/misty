import { beforeEach, expect, it, vi } from "vitest";

const mocks = vi.hoisted(() => ({
  agreed: true,
  asked: [] as string[],
  item: {} as Record<string, unknown>,
  hub: { repos: [], installedIds: [] as string[], bindings: {}, localServers: [] } as Record<
    string,
    unknown
  >,
  config: undefined as undefined | { on: boolean; readonly?: string },
  removable: true,
  change: vi.fn(async (_owner: unknown, _args: unknown) => ({})),
  save: vi.fn(async () => ({})),
  agents: vi.fn(async (_found: unknown, _agents: string[]) => undefined),
  governance: "self_evolving",
  repo: {} as Record<string, unknown>,
  update: undefined as unknown,
  chrome: [] as Record<string, unknown>[],
  chromeOn: vi.fn(async () => true),
  sections: [] as Record<string, unknown>[],
  setCurrent: vi.fn(async () => undefined),
  backups: { folder: null as string | null, daily: false, versions: true, lastAt: null },
  setBackups: vi.fn(async (next: unknown) => next),
  open: vi.fn((route: string) => ({ opened: route })),
}));
vi.mock("@shared/lib/confirmAction", () => ({
  confirmAction: async (message: string) => {
    mocks.asked.push(message);
    return mocks.agreed;
  },
  useConfirmRequest: { getState: () => ({ request: null }) },
}));
vi.mock("@features/agents", () => ({
  agentAccountId: () => "me",
  thisComputerDeviceId: async () => "here",
}));
vi.mock("@features/browser/place/browserTabs", () => ({ browserStore: () => "store" }));
vi.mock("@features/browser/place/extensions", () => ({
  loadExtensions: async () => undefined,
  removeExtension: async () => undefined,
  setExtensionOn: mocks.chromeOn,
  useExtensions: { getState: () => ({ items: mocks.chrome }) },
}));
vi.mock("@features/build/workspaces/deviceExtensions", () => ({
  extensionAnswers: {
    "extensions.list": async () => ({ items: [mocks.item], bots: [], repos: [] }),
    "extensions.change": mocks.change,
    "extensions.repo.save": mocks.save,
    "extensions.repo.remove": async () => ({}),
  },
  findExtension: async (id: string) =>
    id === mocks.item.id ? { hub: mocks.hub, item: mocks.item } : undefined,
  listed: async () => ({ ...mocks.item, config: mocks.config, removable: mocks.removable }),
  setExtensionAgents: mocks.agents,
  updateOf: () => mocks.update,
}));
vi.mock("@features/hub/hubSources", () => ({
  extensionsChanged: { run: () => undefined },
  scannedRepo: (repo: unknown) => repo,
}));
vi.mock("@features/hub/extensionItems", () => ({
  visibleExtensions: (items: unknown[]) => items,
}));
vi.mock("@features/hub/skillManagement", () => ({
  deleteManagedSkill: async () => undefined,
  readSkillContent: async () => ({ content: "# Do it" }),
  updateSkillFromSource: async () => ({ status: "confirm_overwrite" }),
}));
vi.mock("@features/hub/skillStore", () => ({
  loadSkillGovernanceModeFromHost: async () => mocks.governance,
}));
vi.mock("@features/settings/extensions/githubRepos", () => ({
  fetchAndScanGitHubRepo: async () => mocks.repo,
}));
vi.mock("@features/agents/engineCatalog", () => ({ engineModels: async () => [] }));
vi.mock("@features/agents/engine-config/channels", async () => ({
  ...(await vi.importActual<object>("@features/agents/engine-config/channels/engines")),
  ...(await vi.importActual<object>("@features/agents/engine-config/channels/providers")),
  changeChannels: (change: () => Promise<unknown>) => change(),
  PSEUDO_DISABLED: "__disabled__",
  PSEUDO_LOCAL: "__local_settings_json__",
  channelsAPI: {
    list: async () => mocks.sections,
    setCurrent: mocks.setCurrent,
    setEnabled: async () => undefined,
    remove: async () => undefined,
  },
}));
vi.mock("@features/agents/engine-config/clis", () => ({
  cliAPI: {
    status: async () => ({ installed: true, localVersion: "1.2.3" }),
    signedIn: async () => ({ signedIn: true, detail: "ada@example.com" }),
  },
  installCli: async (_engine: string, version: string) => ({ version }),
  refreshCliStatus: async () => undefined,
}));
vi.mock("@features/agents/engine-config/engine-setup", () => ({
  changeEngineSettings: async () => ({}),
  engineSettingsAPI: { get: async () => ({ customModels: { claude: ["opus-next"] } }) },
}));
vi.mock("@api/native/cliManage", () => ({
  notifyCliManageChanged: () => undefined,
  cliManageAPI: {
    info: async () => ({
      managedSupported: true,
      autoUpdate: true,
      binarySource: "managed",
      activeVersion: "1.2.3",
      installedVersions: [{ version: "1.2.3", binaryPath: "/secret/path" }],
      extraArgs: ["--api-key", "sk-args"],
      envVars: [{ name: "TOKEN", value: "sk-env" }],
    }),
    availableVersions: async () => ({ latest: "1.3.0", versions: ["1.3.0", "1.2.3"] }),
  },
}));
vi.mock("@api/native/accountProfiles", () => ({
  notifyAccountProfilesChanged: () => undefined,
  accountProfilesAPI: {
    list: async () => [
      { id: "a1", name: "Work", enabled: true, signedIn: true, configDir: "/secret/dir" },
    ],
  },
}));
vi.mock("@features/files/access", () => ({
  disk: {
    granted: async () => "on",
    backupSettings: async () => mocks.backups,
    setBackupSettings: mocks.setBackups,
  },
  sourcesAPI: {
    places: async () => ({
      sources: [
        {
          id: "s3",
          kind: "bucket",
          name: "Archive",
          origin: {
            type: "cloud",
            service: "s3",
            account: "ada",
            root: "/",
            options: { access_key_id: "sk-option" },
          },
          contents: true,
          availability: "live",
          createdAt: 0,
          indexedAt: null,
          records: 2,
          bytes: 20,
        },
      ],
      volumes: [],
    }),
  },
}));
vi.mock("./openPage", () => ({ openPage: mocks.open }));
vi.mock("@features/account", () => ({}));
vi.mock("@features/account/server-setup", () => ({}));
vi.mock("@features/account/sync", () => ({}));
vi.mock("@features/hub/ownServerStatus", () => ({}));

import { WINDOW_ACTIONS } from "@misty/agent-kit/tools/windowActionsGenerated";
import { hubSections } from "@shared/lib/hubRoute";
import { hubTools } from "./hubTools";

const here = { spaceId: undefined, buildScope: "s", runId: "r", cancelled: () => false };
const call = async (name: keyof typeof hubTools, input: Record<string, unknown> = {}) =>
  (await hubTools[name](input, here)) as Record<string, unknown>;

const skill = {
  id: "x",
  name: "Reviews",
  kind: "skill",
  source: "ada/skills",
  description: "Reviews code",
  installed: false,
  enabledEngines: ["claude", "codex"],
  enabledBots: [],
  securityVerdict: "safe",
};
const repo = {
  owner: "ada",
  repo: "skills",
  repoUrl: "https://github.com/ada/skills",
  commitSha: "abc1234def",
  security: { verdict: "safe", findings: [] as unknown[] },
  extensions: [],
};

beforeEach(() => {
  vi.clearAllMocks();
  Object.assign(mocks, {
    agreed: true,
    asked: [],
    item: { ...skill },
    config: undefined,
    removable: true,
    governance: "self_evolving",
    repo,
    update: undefined,
    chrome: [],
    sections: [],
    backups: { folder: null, daily: false, versions: true, lastAt: null },
  });
});

it("has a tool for each command of the Hub", () => {
  const ofHub = /^(extensions|engines|storage|git|devices|server|health|hub)\./;
  expect(Object.keys(hubTools)).toEqual(WINDOW_ACTIONS.filter((name) => ofHub.test(name)));
});

it("installs what is safe, and asks the owner about what runs a program", async () => {
  await call("extensions.install", { extensionId: "x" });
  expect(mocks.asked).toEqual([]);
  expect(mocks.change).toHaveBeenCalledWith(expect.anything(), {
    id: "x",
    change: { installed: true },
  });

  mocks.change.mockClear();
  mocks.item = { ...skill, kind: "mcp", commandSummary: "npx some-server --all" };
  mocks.agreed = false;
  await expect(call("extensions.install", { extensionId: "x" })).rejects.toThrow(/didn't agree/);
  expect(mocks.asked[0]).toContain("npx some-server --all");
  expect(mocks.change).not.toHaveBeenCalled();
});

it("never installs or updates what Misty blocked, and leaves skills alone when the owner says so", async () => {
  mocks.item = { ...skill, securityVerdict: "blocked" };
  await expect(call("extensions.install", { extensionId: "x" })).rejects.toThrow(/blocked/);
  mocks.item = { ...skill, installed: true };
  mocks.update = { ...repo, security: { verdict: "blocked", findings: [] } };
  await expect(call("extensions.update", { extensionId: "x" })).rejects.toThrow(/blocked/);
  mocks.item = { ...skill };
  mocks.governance = "frozen";
  await expect(call("extensions.install", { extensionId: "x" })).rejects.toThrow(/doesn't let/);
  expect(mocks.change).not.toHaveBeenCalled();
});

it("adds only the version of a repository that was checked, once the owner agrees", async () => {
  const input = { url: repo.repoUrl, commit: "older" };
  await expect(call("extensions.add_repo", input)).rejects.toThrow(/changed/);
  mocks.agreed = false;
  const right = { ...input, commit: repo.commitSha };
  await expect(call("extensions.add_repo", right)).rejects.toThrow(/didn't agree/);
  expect(mocks.save).not.toHaveBeenCalled();
  mocks.agreed = true;
  await call("extensions.add_repo", right);
  expect(mocks.save).toHaveBeenCalledOnce();
});

it("turns an extension off for some agents, and a Chrome extension only off", async () => {
  mocks.item = { ...skill, installed: true };
  await call("extensions.set_enabled", { extensionId: "x", enabled: false, agents: ["codex"] });
  expect(mocks.agents).toHaveBeenCalledWith(expect.anything(), ["claude"]);

  mocks.chrome = [{ id: "c", name: "Blocker", description: "", enabled: false }];
  const chrome = { extensionId: "chrome:c" };
  await expect(call("extensions.set_enabled", { ...chrome, enabled: true })).rejects.toThrow(
    /Only the owner/,
  );
  mocks.chrome = [{ id: "c", name: "Blocker", description: "", enabled: true }];
  await call("extensions.set_enabled", { ...chrome, enabled: false });
  expect(mocks.chromeOn).toHaveBeenCalledWith("c", false);
});

it("leaves removing an MCP server to its own command", async () => {
  mocks.item = { ...skill, kind: "mcp", installed: true };
  mocks.config = { on: true };
  await expect(call("extensions.remove", { extensionId: "x" })).rejects.toThrow(/mcp_remove/);
});

it("shows agent programs and storage without a key, a path of a sign-in or an environment", async () => {
  mocks.sections = [
    {
      engine: "claude",
      enabled: true,
      current: "c1",
      channels: [
        {
          id: "c1",
          hasKey: true,
          config: { name: "Mine", baseUrl: "https://ada:sk-url@api.example.com/v1?key=sk-query" },
        },
      ],
    },
  ];
  const engine = await call("engines.get", { engine: "claude" });
  expect(engine).toMatchObject({ offered: true, addedModels: ["opus-next"] });
  expect(engine.channels).toContainEqual({
    id: "c1",
    name: "Mine",
    address: "https://api.example.com/v1",
    hasKey: true,
    inUse: true,
  });
  const told = JSON.stringify([engine, await call("storage.list")]);
  expect(told).not.toMatch(/sk-|secret/);
});

it("uses only a channel that is saved", async () => {
  mocks.sections = [{ engine: "claude", enabled: true, current: null, channels: [] }];
  const input = { engine: "claude", channelId: "c9" };
  await expect(call("engines.use_channel", input)).rejects.toThrow(/engines-channels/);
  await call("engines.use_channel", { ...input, channelId: "own" });
  expect(mocks.setCurrent).toHaveBeenCalledWith("claude", "__local_settings_json__");
});

it("sends the owner to choose a folder before it backs anything up", async () => {
  await expect(call("storage.back_up")).rejects.toThrow(/files-backups/);
  await expect(call("storage.set_backups", { daily: true })).rejects.toThrow(/files-backups/);
  mocks.backups = { ...mocks.backups, folder: "/backups" };
  await call("storage.set_backups", { daily: true });
  expect(mocks.setBackups).toHaveBeenCalledWith({ ...mocks.backups, daily: true });
});

it("opens each part and section of the Hub, and says what the owner does there", async () => {
  for (const section of ["extensions", "health", ...Object.keys(hubSections)]) {
    const { opened, ownerHasTo } = await call("hub.open", { section });
    expect(opened).toMatch(/^\/hub\?part=/);
    expect(ownerHasTo).toMatch(/only the owner/);
  }
  await expect(call("hub.open", { section: "nowhere" })).rejects.toThrow(/no part/);
});
