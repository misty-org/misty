import { beforeEach, expect, it, vi } from "vitest";

const HOME = "/Users/me/code";
const mac = vi.hoisted(() => ({
  invoke: vi.fn(),
  add: vi.fn(),
  setup: undefined as undefined | Record<string, unknown>,
  run: vi.fn(async () => undefined),
  trust: vi.fn(async () => undefined),
  listed: vi.fn(() => true),
}));
vi.mock("@/native/invoke", () => ({ invoke: mac.invoke }));
vi.mock("@/features/spaces", () => ({
  useProjectRepositoryStore: { getState: () => ({ byProjectId: {} }) },
}));
vi.mock("@/features/settings", () => ({
  getWorktreeDefaults: () => ({ branchPrefix: "ana", startFromRemote: true }),
}));
vi.mock("@/desktop/shell/DesktopLayout/build-page/script_trust", () => ({
  trustScriptConfig: mac.trust,
}));
vi.mock("@/desktop/shell/DesktopLayout/build-page/worktree_setup", () => ({
  readWorktreeSetup: async () => mac.setup,
  runWorktreeSetup: mac.run,
}));
vi.mock("@/desktop/shell/DesktopLayout/build-page/worktrees", async (original) => ({
  ...(await original<object>()),
  addWorktree: mac.add,
  listWorktrees: async () => [
    { path: "/Users/me/code/shop", branch: "main", main: true },
    { path: "/Users/me/code/shop-fix", branch: "fix", main: false },
  ],
}));
vi.mock("./files/workspace_files", () => ({
  listWorkspaceDirectory: async () => [
    { name: "blog", isDir: true },
    { name: ".ssh", isDir: true },
    { name: "notes.md", isDir: false },
    { name: "dist", isDir: true, ignored: true },
  ],
  workspaceAbsolutePath: ({ root }: { root: string }, path: string) => {
    if (path.split("/").includes("..")) throw new Error("Outside the folder.");
    return `${root}/${path}`;
  },
}));
vi.mock("./take_off_list", () => ({ takeOffList: mac.listed }));

import {
  addLocalRepository,
  getLocalRepositories,
} from "@/desktop/shell/DesktopLayout/build-page/repository_registry";
import { getWorkspaceCatalog, replaceWorkspaceCatalog } from "./catalog";
import { workspaceAnswers } from "./device_workspaces";
import { folderHandle } from "./handles";
import { bindWorkspaceFolder } from "./workspace_folder";

const owner = { account: "me", scope: "device-workspaces" };
const id = "local-00000000-0000-4000-8000-000000000001";
const problem = (work: Promise<unknown>) =>
  work.then(
    () => undefined,
    (error: Error) => error.message,
  );

beforeEach(() => {
  vi.clearAllMocks();
  mac.setup = undefined;
  mac.listed.mockReturnValue(true);
  mac.add.mockResolvedValue({ path: `${HOME}/shop-new` });
  mac.invoke.mockImplementation(async (command: string, args: { path?: string }) => {
    if (command === "space_folders_linked") return [HOME];
    if (command === "repository_discover_repos") return [{ relativePath: "blog" }];
    if (command === "repository_clone") return { path: `${HOME}/cloned` };
    return { path: args?.path, git: {} };
  });
  replaceWorkspaceCatalog(owner.scope, {
    groupBy: "none",
    items: [{ id, name: "Shop", status: "todo", lastActivityAt: 1, archived: false }],
  });
  bindWorkspaceFolder(owner.scope, id, `${HOME}/shop`);
  if (!getLocalRepositories(owner.scope).length)
    addLocalRepository(owner.scope, { path: `${HOME}/shop`, isGit: true });
});

it("lists repositories and checkouts without any path", async () => {
  const answer = await workspaceAnswers["workspaces.list"](owner, {});
  expect(answer.repositories[0]).toMatchObject({ name: "Shop", workspace: id });
  expect(answer.repositories[0]!.checkouts.map((tree) => tree.branch)).toEqual(["main", "fix"]);
  expect(JSON.stringify(answer)).not.toContain("/Users/");
});

it("offers folders by a handle, and none outside the ones linked there", async () => {
  const folders = workspaceAnswers["workspaces.folders"];
  const [root] = (await folders(owner, {})).folders;
  expect(root).toMatchObject({ name: "code", path: "" });
  expect(JSON.stringify(root)).not.toContain("/Users/");
  const inside = await folders(owner, { place: { root: root!.root, path: "" } });
  expect(inside.folders.map((item) => [item.name, item.repository])).toEqual([["blog", true]]);
  const elsewhere = { root: await folderHandle("/etc"), path: "" };
  expect(await problem(folders(owner, { place: elsewhere }))).toContain("isn’t linked");
  expect(await problem(folders(owner, { place: { root: root!.root, path: "../.." } }))).toContain(
    "Outside",
  );
});

it("asks before a worktree's setup script runs, and runs only the one that was read", async () => {
  mac.setup = { file: "misty.json", sha256: "abc", command: "npm ci", trusted: false };
  const made = await workspaceAnswers["workspaces.worktree"](owner, {
    workspace: id,
    branch: "ana/new",
    existing: false,
  } as never);
  expect(made).toMatchObject({ setup: { sha256: "abc", command: "npm ci" } });
  expect(mac.add).toHaveBeenCalledWith("me", `${HOME}/shop`, HOME, "ana/new", {
    newBranch: true,
    directory: "ana-new",
    base: undefined,
  });
  expect(mac.run).not.toHaveBeenCalled();
  const run = (sha256: string) =>
    problem(workspaceAnswers["workspaces.setup"](owner, { workspace: made.workspace.id, sha256 }));
  expect(await run("other")).toContain("changed since you read it");
  expect(mac.trust).not.toHaveBeenCalled();
  expect(await run("abc")).toBeUndefined();
  expect(mac.run).toHaveBeenCalledWith(`${HOME}/shop`, `${HOME}/shop-new`);
});

it("renames a workspace, and keeps one with unsaved edits open there", async () => {
  const change = workspaceAnswers["workspaces.change"];
  await change(owner, { workspace: id, change: { name: "  Store  " } });
  expect(getWorkspaceCatalog(owner.scope).items.find((item) => item.id === id)?.name).toBe("Store");
  expect(await problem(change(owner, { workspace: id, change: { name: " " } }))).toBeTruthy();
  mac.listed.mockReturnValue(false);
  expect(await problem(change(owner, { workspace: id, change: { archived: true } }))).toContain(
    "Save or discard",
  );
  expect(await problem(change(owner, { workspace: "gone", change: { name: "x" } }))).toContain(
    "doesn’t have this workspace",
  );
});
