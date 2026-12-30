import { describe, expect, it, vi } from "vitest";

const invokeMock = vi.hoisted(() => vi.fn());
vi.mock("@/native/invoke", () => ({
  invoke: invokeMock,
}));

import { createProjectAccess, resolveProjectTarget } from "./project_access";
import type { ProjectItemChange } from "@misty/work/project/project_access_changes";

const CHANGES: ProjectItemChange[] = [
  { action: "createFile", relative: "a.ts" },
  { action: "createFolder", relative: "src" },
  { action: "rename", relative: "a.ts", name: "b.ts", expected: "r1" },
  { action: "undoCreate", relative: "a.ts", expected: "r1", directory: false },
  { action: "duplicate", relative: "a.ts", expected: "r1" },
  { action: "trash", relative: "a.ts", expected: "r1" },
  { action: "restoreTrash", relative: "a.ts", receipt: "t1" },
  { action: "redoTrash", relative: "a.ts", expected: "r1", receipt: "t1" },
  {
    action: "move",
    items: [{ relative: "a.ts", expected: "r1" }],
    destination: "src",
    destinationExpected: "r2",
  },
];

describe("project_access", () => {
  it("resolves local, Misty device, and SSH targets", () => {
    expect(resolveProjectTarget("local", "acc-1", "/repo")).toEqual({
      kind: "local",
      account: "acc-1",
      root: "/repo",
    });
    expect(resolveProjectTarget("device:dev-9", "acc-1", "/repo")).toEqual({
      kind: "device",
      account: "acc-1",
      deviceId: "dev-9",
      root: "/repo",
    });
    expect(resolveProjectTarget("ssh:prod-box", "acc-1", "/srv/app")).toEqual({
      kind: "ssh",
      account: "acc-1",
      remote: "prod-box",
      root: "/srv/app",
    });
    expect(resolveProjectTarget("local", "acc-1", "ssh:prod-box:/srv/app")).toEqual({
      kind: "ssh",
      account: "acc-1",
      remote: "prod-box",
      root: "/srv/app",
    });
  });

  it("dispatches typed requests to project_access_call", async () => {
    invokeMock.mockResolvedValueOnce({
      kind: "gitCommits",
      data: [
        {
          sha: "abc1234",
          shortSha: "abc1234",
          subject: "Init",
          author: "Me",
          dateIso: "",
          parentIds: [],
          decorations: "",
          body: "",
        },
      ],
    });
    const access = createProjectAccess({ kind: "local", account: "acc", root: "/repo" });
    const commits = await access.gitCommits({ limit: 50 });
    expect(commits).toHaveLength(1);
    expect(invokeMock).toHaveBeenCalledWith("project_access_call", {
      target: { kind: "local", account: "acc", root: "/repo" },
      request: { op: "gitCommits", limit: 50, offset: 0, anchor: null },
    });
  });

  // The Rust crate reads the same file, so a name only one side knows fails there.
  it("sends the requests the project crate is tested with", async () => {
    const access = createProjectAccess({ kind: "local", account: "acc", root: "/repo" });
    const calls: { [K in Exclude<keyof typeof access, "target">]: () => Promise<unknown> } = {
      listDir: () => access.listDir("src"),
      readFile: () => access.readFile("a.ts"),
      writeFile: () => access.writeFile("a.ts", "rev", "text"),
      createFile: () => access.createFile("a.ts", "text"),
      saveFile: () => access.saveFile("a.ts", "rev", "text"),
      readBytes: () => access.readBytes("a.png", 5, 10),
      waitForChange: () => access.waitForChange("a.ts", "rev"),
      waitForRuns: () => access.waitForRuns("log:5"),
      runFiles: () => access.runFiles("run", ["a.ts"], true),
      trashEntry: () => access.trashEntry("a.ts", "rev"),
      indexFiles: () => access.indexFiles(),
      searchText: () =>
        access.searchText("todo", {
          caseSensitive: true,
          wholeWord: true,
          regex: true,
          include: "*.ts",
          exclude: "dist",
        }),
      gitStatus: () => access.gitStatus(),
      gitCommits: () => access.gitCommits({ limit: 5, offset: 5, anchor: "abc1234" }),
      gitBranches: () => access.gitBranches(),
      gitStage: () => access.gitStage(["a.ts"]),
      gitUnstage: () => access.gitUnstage(["a.ts"]),
      gitCommit: () => access.gitCommit("Start", { selection: "staged", signed: true }),
      gitPull: () => access.gitPull(),
      gitDiscard: () => access.gitDiscard("a.ts", true),
      gitReview: () => access.gitReview("base", "main"),
      gitCommitDiff: () => access.gitCommitDiff("abc1234", 1),
      gitSwitchBranch: () => access.gitSwitchBranch("topic", true),
      gitBranchCreate: () => access.gitBranchCreate("topic", "main", true),
      gitRemotesList: () => access.gitRemotesList(),
      gitPushSafe: () => access.gitPushSafe({ setUpstream: true }),
      gitFetchBranch: () => access.gitFetchBranch("topic"),
      gitWorktreeList: () => access.gitWorktreeList(),
      gitWorktreeAdd: () => access.gitWorktreeAdd("../tree", "topic", true),
      gitConflict: () => access.gitConflict("a.ts"),
      gitResolveConflict: async () => {
        for (const resolution of [
          { action: "save", content: "a" },
          { action: "keep_file" },
        ] as const)
          await access.gitResolveConflict("a.ts", "r1", resolution).catch(() => {});
      },
      gitCommitState: () => access.gitCommitState(),
      gitCommitAction: async () => {
        const at = { checkoutId: "c", head: "abc1234", branch: "main" };
        const paused = { sha: "abc1234", revision: "r1", canContinue: true };
        const pick = { ...at, paused: { operation: "cherryPick", ...paused } } as const;
        await access.gitCommitAction(pick, { action: "continue" }).catch(() => {});
        const change = { action: "branch", sha: "abc1234", name: "topic" } as const;
        await access.gitCommitAction({ ...at, paused: null }, change);
      },
      changeItems: async () => {
        for (const change of CHANGES) await access.changeItems(change).catch(() => {});
      },
      findFiles: () => access.findFiles("a"),
      htmlPreview: () => access.htmlPreview("a.html"),
      copyItem: () => access.copyItem("/other/a.ts", "src"),
      repoScripts: () => access.repoScripts(),
      trustRepoScripts: () => access.trustRepoScripts("misty.json", "0".repeat(64)),
      runRepoScript: () => access.runRepoScript("setup"),
      setUpWorktree: () => access.setUpWorktree("/tree"),
      forge: () => access.forge("repo_pr_list", { folder: "", state: "open" }),
    };
    invokeMock.mockReset();
    invokeMock.mockResolvedValue({ kind: "none" });
    for (const call of Object.values(calls)) await call().catch(() => {});
    const sent = invokeMock.mock.calls.map((call) => call[1].request);
    await expect(`${JSON.stringify(sent, null, 2)}\n`).toMatchFileSnapshot(
      "../../../../packages/work/src/project/project_access_requests.json",
    );
  });
});
