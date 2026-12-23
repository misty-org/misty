import { beforeEach, expect, it, vi } from "vitest";

const hub = vi.hoisted(() => ({
  save: vi.fn(async () => undefined),
  install: vi.fn(async () => undefined),
  setEnabled: vi.fn(async () => undefined),
  scan: vi.fn(),
  servers: [] as Record<string, unknown>[],
  skills: [] as Record<string, unknown>[],
  repos: [] as Record<string, unknown>[],
}));
vi.mock("@/features/agents", () => ({ directAppsAPI: { list: async () => [] } }));
vi.mock("@/features/engine-config/mcp", () => ({
  mcpAPI: {
    inventory: async () => ({ engines: [{ config: { entries: hub.servers } }] }),
    setEnabled: hub.setEnabled,
  },
}));
vi.mock("@/features/extensions/github_repos", () => ({
  fetchAndScanGitHubRepo: hub.scan,
  loadExtensionHubState: async () => ({ repos: hub.repos, installedIds: [], bindings: {} }),
  removeExtensionRepo: vi.fn(),
  saveExtensionInstall: hub.install,
  saveExtensionRepo: hub.save,
}));
vi.mock("@/features/sessions/desktop_persistence", () => ({
  desktopBotsPersistence: { list: async () => [{ botId: "b1", name: "Harbor" }] },
}));
vi.mock("@/desktop/shell/DesktopLayout/hub/hub_sources", async (original) => ({
  ...(await original<object>()),
  extensionsChanged: { run: vi.fn() },
  findRepoUpdates: async () => ({}),
  readLocalSkills: async () => hub.skills,
  signOutOfApp: vi.fn(),
}));

import { extensionAnswers } from "./device_extensions";

const owner = { account: "me", scope: "s" };
const server = {
  id: "claude:files",
  name: "files",
  engine: "claude",
  transport: "stdio",
  command: "/Users/me/bin/files-mcp",
  enabled: true,
  writable: true,
};
const remote = {
  ...server,
  id: "claude:remote",
  name: "remote",
  command: null,
  url: "https://ana:secret@mcp.example.com/sse?token=secret",
};
const list = () => extensionAnswers["extensions.list"](owner, {});
const problem = (work: Promise<unknown>) =>
  work.then(
    () => undefined,
    (error: Error) => error.message,
  );

beforeEach(() => {
  vi.clearAllMocks();
  hub.servers = [server, remote];
  hub.skills = [];
  hub.repos = [];
});

it("tells no path, sign-in or token of a server", async () => {
  const answer = await list();
  const files = answer.items.find((item) => item.name === "files");
  expect(files).toMatchObject({
    description: "files-mcp",
    path: "files-mcp",
    config: { on: true },
  });
  expect(answer.items.find((item) => item.name === "remote")?.url).toBe(
    "https://mcp.example.com/sse",
  );
  expect(JSON.stringify(answer)).not.toMatch(/\/Users\/|secret/);
  expect(answer.bots).toEqual([{ id: "b1", name: "Harbor" }]);
});

it("turns a server off in its file, and only one that exists and may be written", async () => {
  const change = extensionAnswers["extensions.change"];
  const idOf = async (name: string) => (await list()).items.find((item) => item.name === name)!.id;
  await change(owner, { id: await idOf("files"), change: { config: false } });
  expect(hub.setEnabled).toHaveBeenCalledWith(server, false, null);
  expect(await problem(change(owner, { id: "gone", change: { config: false } }))).toContain(
    "doesn’t have this extension",
  );
  hub.servers = [{ ...server, writable: false }];
  const id = await idOf("files");
  expect(await problem(change(owner, { id, change: { config: false } }))).toContain("own file");
  expect(hub.setEnabled).toHaveBeenCalledTimes(1);
});

it("adds a repository only at the commit that was read, and never a blocked one", async () => {
  const save = (commit: string) =>
    problem(extensionAnswers["extensions.repo.save"](owner, { url: "https://x.test/a", commit }));
  hub.scan.mockResolvedValue({ commitSha: "new", security: { verdict: "safe" } });
  expect(await save("old")).toContain("changed since you read it");
  hub.scan.mockResolvedValue({ commitSha: "new", security: { verdict: "blocked" } });
  expect(await save("new")).toContain("blocked");
  expect(hub.save).not.toHaveBeenCalled();
  hub.scan.mockResolvedValue({ commitSha: "new", security: { verdict: "warning" } });
  expect(await save("new")).toBeUndefined();
  expect(hub.save).toHaveBeenCalledTimes(1);
});
