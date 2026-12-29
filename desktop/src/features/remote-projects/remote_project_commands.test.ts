import { readFileSync } from "node:fs";
import { beforeEach, expect, it, vi } from "vitest";

const native = vi.hoisted(() => vi.fn());
vi.mock("@tauri-apps/api/core", () => ({ invoke: native }));
vi.mock("@/shared/platform/tauri", () => ({ hasTauriInternals: () => true }));

import { invoke } from "@/native/invoke";
import { elsewherePort } from "@/shared/platform/native_invoke";
import { setWorkspaceFileDirty } from "@/features/app-windows/recovery/unsaved_changes";
import {
  repositoryCommitAPI,
  repositoryConflictAPI,
  repositoryForgeAPI,
} from "@/features/agents/project_repository";
import {
  indexWorkspaceFiles,
  listWorkspaceDirectory,
  readWorkspaceFile,
  readWorkspaceText,
  saveWorkspaceFile,
  searchWorkspaceFiles,
  watchWorkspaceFile,
} from "@/desktop/shell/DesktopLayout/workbench/workspaces/files/workspace_files";
import { readWorkspaceFolder } from "@/desktop/shell/DesktopLayout/workbench/workspaces/workspace_folder";
import {
  isScriptConfigTrusted,
  trustScriptConfig,
} from "@/desktop/shell/DesktopLayout/workbench/script_trust";
import {
  readWorktreeSetup,
  runWorktreeSetup,
} from "@/desktop/shell/DesktopLayout/workbench/worktree_setup";
import { filesAPI } from "@/features/agents/context-panel/files/files_api";
import { addWorktree, listWorktrees } from "@/desktop/shell/DesktopLayout/workbench/worktrees";
import type { ProjectRequest } from "./project_access";
import { FORGE_COMMANDS } from "@misty/work/project/remote_forge_commands";
import { runElsewhere } from "./remote_project_commands";

const ROOT = "ssh:box:/srv/site";
const owner = { account: "me", root: ROOT };

const status = {
  branch: "topic",
  upstream: "origin/topic",
  ahead: 1,
  behind: 0,
  prefix: "",
  hasRemotes: true,
  entries: [
    { path: "a.ts", status: "MM", staged: true, unstaged: true },
    { path: "b.ts", status: "UU", conflicted: true },
    { path: "c.ts", status: "??", untracked: true },
  ],
};
const patch = [
  "diff --git a/old name.ts b/new.ts\nsimilarity index 90%\nrename from old name.ts\nrename to new.ts\n--- a/old name.ts\t\n+++ b/new.ts\n@@ -1 +1 @@\n--- gone\n+++ here\n",
  'diff --git "a/caf\\303\\251.ts" "b/caf\\303\\251.ts"\nold mode 100644\nnew mode 100755\n',
].join("");
const file = { kind: "text", text: "one", size: 3, mtimeMs: 1, truncated: false, revision: "r1" };

const commitState = { checkoutId: "c", head: "abc1234", branch: "main", paused: null };

/** What a server answers. It has the project at /srv/site and nothing else. */
const answers: Record<string, unknown> = {
  listDir: { kind: "dirEntries", data: [{ name: "src", isDir: true, size: 0, mtimeMs: 0 }] },
  readFile: { kind: "fileContent", data: file },
  writeFile: { kind: "revision", data: { revision: "r2" } },
  indexFiles: { kind: "index", data: [{ rel: "src/a.ts", name: "a.ts", isDir: false }] },
  searchText: { kind: "searchHits", data: [{ path: "a.ts", line: 1, column: 1, text: "one" }] },
  waitForChange: { kind: "changed", data: { changed: true } },
  gitStatus: { kind: "gitStatus", data: status },
  gitReview: { kind: "gitReview", data: { label: "working tree", base: "main", patch } },
  gitCommitDiff: { kind: "diff", data: { patch } },
  gitCommits: { kind: "gitCommits", data: [] },
  gitBranches: {
    kind: "gitBranches",
    data: { current: "topic", upstream: null, head: "h", branches: [{ name: "main", oid: "m" }] },
  },
  gitRemotesList: { kind: "gitRemotes", data: [{ name: "origin", fetchUrl: "git@host:a/b.git" }] },
  gitCommit: { kind: "text", data: { text: "done" } },
  gitPull: { kind: "text", data: { text: "" } },
  gitDiscard: { kind: "text", data: { text: "" } },
  gitConflict: { kind: "gitConflict", data: { kind: "both_modified", revision: "c1", text: "a" } },
  gitResolveConflict: { kind: "gitConflict", data: null },
  gitCommitState: { kind: "gitCommitState", data: commitState },
  gitCommitAction: { kind: "gitCommitOutcome", data: "applied" },
  changeItems: { kind: "itemsChanged", data: "receipt" },
  readBytes: { kind: "bytes", data: { version: "v", size: 3, base64: "AQID" } },
  findFiles: {
    kind: "found",
    data: [{ path: "/private/srv/site/src/a.ts", relative: "src/a.ts", isDir: false }],
  },
  htmlPreview: { kind: "text", data: { text: "<p>" } },
  copyItem: { kind: "copied", data: { path: "/srv/site/src/b copy.ts", isDir: false } },
  repoScripts: {
    kind: "repoScripts",
    data: { sourceFile: "misty.json", sha256: "a".repeat(64), scripts: { setup: "make" } },
  },
  runRepoScript: { kind: "text", data: { text: "ran" } },
  setUpWorktree: { kind: "worktreeSetUp", data: { copiedFiles: [] } },
  gitPushSafe: { kind: "gitMutation", data: { conflictedFiles: [], paused: false } },
  gitWorktreeList: {
    kind: "gitWorktrees",
    data: [
      { path: "/srv/main", main: true, branch: "refs/heads/main" },
      { path: "/srv/site", main: false, branch: "refs/heads/topic" },
    ],
  },
};

const asked = () =>
  native.mock.calls
    .filter(([command]) => command === "project_access_call")
    .map(([, args]) => args.request as ProjectRequest);

beforeEach(() => {
  elsewherePort.call = runElsewhere;
  native.mockReset().mockImplementation(async (command: string, args: unknown) => {
    if (command !== "project_access_call") throw new Error(`ran here: ${command}`);
    const { op } = (args as { request: ProjectRequest }).request;
    return answers[op] ?? { kind: "ok" };
  });
});

it("does everything of a project on a server there, and nothing here", async () => {
  const folder = await readWorkspaceFolder("me", ROOT);
  expect(folder).toMatchObject({
    path: ROOT,
    git: { repo_root: ROOT, repo_name: "main", branch: "topic", linked_worktree: true, ahead: 1 },
  });
  expect(await listWorkspaceDirectory(owner, "src")).toMatchObject([{ name: "src" }]);
  expect((await readWorkspaceFile(owner, "src/a.ts")).file).toMatchObject({ text: "one" });
  expect(await readWorkspaceText(owner, "src/a.ts")).toBe("one");
  await saveWorkspaceFile(owner, "src/a.ts", "one", "two");
  expect(await indexWorkspaceFiles(owner)).toEqual(["src/a.ts"]);
  const search = { caseSensitive: true, wholeWord: false, regex: false, include: "", exclude: "" };
  expect(await searchWorkspaceFiles(owner, "one", search)).toHaveLength(1);
  expect(await watchWorkspaceFile(owner, "src/a.ts", "w1", "r1")).toBe("changed");

  const api = repositoryForgeAPI;
  expect(await api.status(ROOT)).toMatchObject({
    staged: [{ path: "a.ts", status: "M" }],
    unstaged: [
      { path: "a.ts", status: "M" },
      { path: "b.ts", status: "U" },
    ],
    untracked: ["c.ts"],
  });
  const { files } = await api.workingDiff(ROOT, "all");
  expect(files.map(({ patch: _, ...rest }) => rest)).toEqual([
    { path: "new.ts", previousPath: "old name.ts", added: 1, removed: 1 },
    { path: "café.ts", previousPath: null, added: 0, removed: 0 },
  ]);
  expect(files.map((item) => item.patch).join("")).toBe(patch);
  await api.diffBase(ROOT);
  await api.commitDiff(ROOT, "abc1234");
  await api.commits(ROOT);
  await api.stage(ROOT, ["a.ts"]);
  await api.unstage(ROOT, ["a.ts"]);
  await api.discard(ROOT, "a.ts", false);
  await api.pull(ROOT);
  await api.push(ROOT);
  await api.commitAndPush(ROOT, "Say it", true, "staged");
  await api.switchBranch(ROOT, "me", { kind: "local", name: "main", current: "topic", head: "h" });
  expect(await api.remoteInfo(ROOT)).toMatchObject({ root: ROOT, defaultBranch: "main" });
  expect((await listWorktrees("me", ROOT)).map((tree) => tree.path)).toEqual([
    "ssh:box:/srv/main",
    ROOT,
  ]);
  const made = await addWorktree("me", ROOT, "ssh:box:/srv", "next", { base: "main" });
  expect(made.path).toBe("ssh:box:/srv/next");

  // The only commands that ran here carry a request to that one server.
  const commands = new Set(native.mock.calls.map(([command]) => command));
  expect([...commands]).toEqual(["project_access_call"]);
  for (const [, args] of native.mock.calls)
    expect(args.target).toMatchObject({ kind: "ssh", remote: "box", root: "/srv/site" });
  expect(asked().flatMap((request) => ("relative" in request ? [request.relative] : []))).toEqual([
    "src",
    ...Array(4).fill("src/a.ts"),
  ]);
  expect(asked().filter(({ op }) => op === "writeFile")).toEqual([
    { op: "writeFile", relative: "src/a.ts", expectedRevision: "r1", content: "two" },
  ]);
});

it("resolves conflicts, continues and undoes there with the same answers as here", async () => {
  const target = { account: "me", folder: ROOT };
  const conflict = { ...target, path: "a.ts" };
  const seen = await repositoryConflictAPI.inspect(conflict);
  expect(seen).toMatchObject({ kind: "both_modified", revision: "c1" });
  const save = { action: "save", content: "b" } as const;
  expect(await repositoryConflictAPI.change(conflict, seen.revision, save)).toBeNull();
  const state = await repositoryCommitAPI.state(target);
  expect(await repositoryCommitAPI.apply(target, state, { action: "continue" })).toBe("applied");

  setWorkspaceFileDirty("draft", "view", true);
  await expect(repositoryCommitAPI.apply(target, state, { action: "abort" })).rejects.toThrow(
    "Save editor drafts",
  );
  setWorkspaceFileDirty("draft", "view", false);

  const request = { action: "restoreTrash", relative: "a.ts", receipt: "t1" };
  const undone = await invoke("project_workspace_mutate", {
    account: "me",
    workspaceRoot: ROOT,
    request,
  });
  expect(undone).toBe("receipt");
  expect(asked()).toEqual([
    { op: "gitConflict", path: "a.ts" },
    { op: "gitResolveConflict", path: "a.ts", expected: "c1", resolution: save },
    { op: "gitCommitState" },
    { op: "gitCommitAction", expected: state, change: { action: "continue" } },
    { op: "changeItems", change: request },
  ]);
});

it("does pull requests and issues there, with that computer's sign-in", async () => {
  const list = readFileSync("desktop/src-tauri/crates/misty-core/src/project/forge/commands.rs", "utf8");
  const boards = /^repo_github_(discover|project|change)/;
  const there = [...list.matchAll(/^ {12}(repo_\w+) \[/gm)].map(([, name]) => name);
  expect([...FORGE_COMMANDS]).toEqual(there.filter((name) => !boards.test(name)));

  answers.forge = { kind: "forge", data: [{ number: 7 }] };
  expect(await repositoryForgeAPI.pullRequests(ROOT)).toEqual([{ number: 7 }]);
  // A repository of its own inside the project.
  await repositoryForgeAPI.reviewers(
    { folder: `${ROOT}/lib`, account: "me", remote: "r", number: 7, url: "u", headSha: "h" },
    1,
  );
  expect(native.mock.calls.map(([, args]) => args.target.root)).toEqual([
    "/srv/site",
    "/srv/site/lib",
  ]);
  expect(asked()[1]).toEqual({
    op: "forge",
    command: "repo_pr_reviewers",
    args: {
      target: { folder: "", account: "", remote: "r", number: 7, url: "u", headSha: "h" },
      page: 1,
    },
  });
  native.mockRejectedValueOnce("GitHub's program (gh) isn't signed in on this computer.");
  await expect(repositoryForgeAPI.pullRequests(ROOT)).rejects.toThrow("isn't signed in on box.");
});

it("finds, shows, copies and makes files there", async () => {
  const find = { account: "me", folder: ROOT, query: "a" };
  expect(await invoke("project_find_files", find)).toEqual([
    { path: `${ROOT}/src/a.ts`, relative: "src/a.ts", isDir: false },
  ]);
  expect(await filesAPI.htmlPreview(`${ROOT}/a.html`)).toBe("<p>");
  expect((await filesAPI.readBytes(`${ROOT}/a.png`)).byteLength).toBe(3);
  await filesAPI.createFile(`${ROOT}/plan.md`);
  await filesAPI.trash(`${ROOT}/plan.md`);
  const copied = await filesAPI.paste("ssh:box:/srv/main/b.ts", `${ROOT}/src`);
  expect(copied.path).toBe(`${ROOT}/src/b copy.ts`);
  expect(asked().slice(-3)).toEqual([
    { op: "createFile", relative: "plan.md", content: "" },
    { op: "trashEntry", relative: "plan.md" },
    { op: "copyItem", from: "/srv/main/b.ts", to: "src" },
  ]);
  // An item of a folder that wasn't opened yet is asked for from its own folder.
  await filesAPI.createFile("ssh:new:/srv/chat/plan.md");
  expect(native.mock.calls.at(-1)?.[1]).toMatchObject({
    target: { remote: "new", root: "/srv/chat" },
    request: { relative: "plan.md" },
  });
  const calls = native.mock.calls.length;
  for (const [from, to] of [
    ["/Users/me/b.ts", ROOT],
    [`${ROOT}/b.ts`, "/Users/me"],
    ["device:mini:/b.ts", ROOT],
  ] as const)
    await expect(filesAPI.paste(from, to)).rejects.toThrow("same computer");
  expect(native).toHaveBeenCalledTimes(calls);
});

it("asks that computer before it counts a repository's scripts as allowed", async () => {
  const setup = await readWorktreeSetup("scope", ROOT);
  expect(setup).toMatchObject({ command: "make", trusted: false });
  const { file: name, sha256 } = setup!;
  native.mockRejectedValueOnce("The repository's scripts changed. Look at them again.");
  await expect(trustScriptConfig("scope", ROOT, name, sha256)).rejects.toThrow("changed");
  expect(isScriptConfigTrusted("scope", ROOT, name, sha256)).toBe(false);
  await trustScriptConfig("scope", ROOT, name, sha256);
  expect(isScriptConfigTrusted("scope", ROOT, name, sha256)).toBe(true);
  await runWorktreeSetup(ROOT, "ssh:box:/srv/next");
  expect(await invoke("project_misty_json_run", { folder: ROOT, script: "setup" })).toBe("ran");
  expect(asked().slice(-3)).toEqual([
    { op: "trustRepoScripts", file: "misty.json", sha256 },
    { op: "setUpWorktree", path: "/srv/next" },
    { op: "runRepoScript", script: "setup" },
  ]);
});

it("refuses what can't be done there instead of doing it here", async () => {
  for (const [command, args] of Object.entries({
    project_terminal_open: { cwd: ROOT },
    project_reveal_path: { account: "me", path: `${ROOT}/a.ts` },
    engine_start: { request: { cwd: ROOT } },
    repo_git_clone: { url: "x", parentFolder: ROOT },
  }))
    await expect(invoke(command, args), command).rejects.toThrow("another computer");
  // A new worktree can't be made from one computer onto another.
  await expect(addWorktree("me", ROOT, "/Users/me", "next")).rejects.toThrow("same computer");
  await expect(addWorktree("me", "/Users/me/site", "ssh:box:/srv", "next")).rejects.toThrow();
  expect(native).not.toHaveBeenCalled();
});

it("says when a file changed there since it was read, and keeps a failed push apart", async () => {
  const changed = "File changed on disk since it was opened.";
  await readWorkspaceText(owner, "x.ts");
  native.mockRejectedValueOnce(changed);
  await expect(saveWorkspaceFile(owner, "x.ts", "one", "two")).rejects.toThrow(changed);
  // Text that wasn't the last one read is compared in full.
  await saveWorkspaceFile(owner, "x.ts", "other", "two");
  expect(asked().at(-1)).toMatchObject({ op: "writeFile", expected: "other" });
  native.mockImplementation(async (_: string, args: { request: ProjectRequest }) => {
    if (args.request.op === "gitPushSafe") throw "The remote said no.";
    return answers[args.request.op];
  });
  await expect(repositoryForgeAPI.commitAndPush(ROOT, "Say it", true)).rejects.toEqual({
    pushError: "The remote said no.",
  });
});
