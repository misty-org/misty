import { beforeEach, expect, it, vi } from "vitest";

const native = vi.hoisted(() => vi.fn());
vi.mock("@tauri-apps/api/core", () => ({ invoke: native }));
vi.mock("@/shared/platform/tauri", () => ({ hasTauriInternals: () => true }));

import { invoke } from "@/native/invoke";
import { elsewherePort } from "@/shared/platform/native_invoke";
import { repositoryForgeAPI } from "@/features/agents/project_repository";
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
  addWorktree,
  listWorktrees,
} from "@/desktop/shell/DesktopLayout/workbench/worktrees";
import type { ProjectRequest } from "./project_access";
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
  native.mockReset().mockImplementation(async (command: string, args: Record<string, never>) => {
    if (command === "project_ssh_allow_folder") return args.folder;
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
  expect([...commands].sort()).toEqual(["project_access_call", "project_ssh_allow_folder"]);
  for (const [command, args] of native.mock.calls)
    if (command === "project_access_call")
      expect(args.target).toMatchObject({ kind: "ssh", remote: "box", root: "/srv/site" });
    else expect(args).toEqual({ remote: "box", folder: "/srv/next" });
  expect(asked().flatMap((request) => ("relative" in request ? [request.relative] : []))).toEqual([
    "src",
    ...Array(4).fill("src/a.ts"),
  ]);
  expect(asked().filter(({ op }) => op === "writeFile")).toEqual([
    { op: "writeFile", relative: "src/a.ts", expectedRevision: "r1", content: "two" },
  ]);
});

it("refuses what can't be done there instead of doing it here", async () => {
  for (const [command, args] of Object.entries({
    project_terminal_open: { cwd: ROOT },
    repo_pr_create: { folder: ROOT, title: "" },
    repo_git_conflict: { folder: ROOT, account: "me", path: "a.ts" },
    project_reveal_path: { account: "me", path: `${ROOT}/a.ts` },
    engine_start: { request: { cwd: ROOT } },
    repo_git_clone: { url: "x", parentFolder: ROOT },
    project_workspace_mutate: {
      account: "me",
      workspaceRoot: ROOT,
      request: { action: "duplicate", relative: "a.ts", expected: "1" },
    },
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
