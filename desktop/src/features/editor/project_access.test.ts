import { describe, expect, it, vi } from "vitest";

const invokeMock = vi.hoisted(() => vi.fn());
vi.mock("@/native/invoke", () => ({
  invoke: invokeMock,
}));

import {
  createProjectAccess,
  resolveProjectTarget,
  type ProjectGitPreviewRequest,
  type ProjectGitRebaseStep,
} from "./project_access";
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

const PREVIEWS: ProjectGitPreviewRequest[] = [
  { kind: "amend", stageAll: true },
  { kind: "merge", source: "topic", into: "main", noFf: true, squash: true },
  { kind: "deleteBranch", name: "topic", force: true },
  { kind: "renameBranch", oldName: "topic", newName: "feature" },
  { kind: "deleteTag", name: "v1" },
  { kind: "removeRemote", name: "origin" },
  { kind: "dropStash", index: 1 },
  { kind: "forcePush", remote: "origin", branch: "main" },
  { kind: "reset", target: "abc1234", mode: "hard" },
  { kind: "rebase", onto: "main", branch: "topic" },
  { kind: "cherryPick", sha: "abc1234" },
  { kind: "revert", sha: "abc1234" },
  { kind: "bisectStart", bad: "HEAD", good: "abc1234" },
  { kind: "worktreeAdd", path: "../tree", branch: "topic", createBranch: true },
  { kind: "worktreeRemove", path: "../tree", force: true },
  { kind: "undo", id: "id" },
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
    const commits = await access.gitCommits({ all: true, limit: 50 });
    expect(commits).toHaveLength(1);
    expect(invokeMock).toHaveBeenCalledWith("project_access_call", {
      target: { kind: "local", account: "acc", root: "/repo" },
      request: { op: "gitCommits", limit: 50, offset: 0, all: true, anchor: null, search: null },
    });
  });

  // The Rust crate reads the same file, so a name only one side knows fails there.
  it("sends the requests the project crate is tested with", async () => {
    const access = createProjectAccess({ kind: "local", account: "acc", root: "/repo" });
    const step: ProjectGitRebaseStep = {
      sha: "abc1234",
      shortSha: "abc1234",
      subject: "Init",
      author: "Me",
      message: "Init",
      action: "reword",
      newMessage: "Start",
    };
    const calls: { [K in Exclude<keyof typeof access, "target">]: () => Promise<unknown> } = {
      listDir: () => access.listDir("src"),
      readFile: () => access.readFile("a.ts"),
      writeFile: () => access.writeFile("a.ts", "rev", "text"),
      createFile: () => access.createFile("a.ts", "text"),
      createFolder: () => access.createFolder("src"),
      saveFile: () => access.saveFile("a.ts", "rev", "text"),
      readBytes: () => access.readBytes("a.png", 5, 10),
      waitForChange: () => access.waitForChange("a.ts", "rev"),
      waitForRuns: () => access.waitForRuns("log:5"),
      runFiles: () => access.runFiles("run", ["a.ts"], true),
      trashEntry: () => access.trashEntry("a.ts", "rev"),
      renameEntry: () => access.renameEntry("a.ts", "b.ts", "rev"),
      deleteEntry: () => access.deleteEntry("a.ts"),
      indexFiles: () => access.indexFiles(),
      searchText: () =>
        access.searchText("todo", {
          caseSensitive: true,
          wholeWord: true,
          regex: true,
          include: "*.ts",
          exclude: "dist",
        }),
      gitAvailability: () => access.gitAvailability(),
      gitStatus: () => access.gitStatus(),
      gitCommits: () =>
        access.gitCommits({ limit: 5, offset: 5, all: true, anchor: "abc1234", search: "fix" }),
      gitBranches: () => access.gitBranches(),
      gitStage: () => access.gitStage(["a.ts"]),
      gitUnstage: () => access.gitUnstage(["a.ts"]),
      gitCommit: () => access.gitCommit("Start", { selection: "staged", signed: true }),
      gitPull: () => access.gitPull(),
      gitDiscard: () => access.gitDiscard("a.ts", true),
      gitWorkingDiff: () => access.gitWorkingDiff("staged"),
      gitReview: () => access.gitReview("base", "main"),
      gitCommitDiff: () => access.gitCommitDiff("abc1234", 1),
      gitCommitDetails: () => access.gitCommitDetails("abc1234", 1),
      gitFileDiff: () => access.gitFileDiff("a.ts", true),
      gitSwitchBranch: () => access.gitSwitchBranch("topic", true),
      gitBranchCreate: () => access.gitBranchCreate("topic", "main", true),
      gitBranchRename: () => access.gitBranchRename("topic", "feature"),
      gitBranchDelete: () => access.gitBranchDelete("topic", true),
      gitCommitAmend: () => access.gitCommitAmend("Start", true),
      gitFetch: () => access.gitFetch("origin", true),
      gitMerge: () => access.gitMerge("topic", { into: "main", noFf: true, squash: true }),
      gitCherryPick: () => access.gitCherryPick("abc1234"),
      gitRevert: () => access.gitRevert("abc1234"),
      gitContinue: () => access.gitContinue(),
      gitStop: () => access.gitStop(),
      gitStashList: () => access.gitStashList(),
      gitStashSave: () => access.gitStashSave("wip", true),
      gitStashApply: () => access.gitStashApply(1, true, "abc1234"),
      gitStashDrop: () => access.gitStashDrop(1, "abc1234"),
      gitTagsList: () => access.gitTagsList(),
      gitTagCreate: () => access.gitTagCreate("v1", "abc1234", "One"),
      gitTagDelete: () => access.gitTagDelete("v1"),
      gitTagPush: () => access.gitTagPush("v1", "origin"),
      gitRemotesList: () => access.gitRemotesList(),
      gitRemoteAdd: () => access.gitRemoteAdd("origin", "https://example.com/a.git"),
      gitRemoteRename: () => access.gitRemoteRename("origin", "upstream"),
      gitRemoteRemove: () => access.gitRemoteRemove("origin"),
      gitPushSafe: () =>
        access.gitPushSafe({
          remote: "origin",
          branch: "main",
          forceWithLease: true,
          expectedRemoteSha: "abc1234",
          setUpstream: true,
        }),
      gitPreviewAction: async () => {
        for (const preview of PREVIEWS) await access.gitPreviewAction(preview).catch(() => {});
      },
      gitRecoveryList: () => access.gitRecoveryList(),
      gitRecoveryUndo: () => access.gitRecoveryUndo("id", "abc1234"),
      gitRebasePlan: () => access.gitRebasePlan("main", "topic"),
      gitRebaseStatus: () => access.gitRebaseStatus(),
      gitRebaseStart: () => access.gitRebaseStart("main", [step], "topic"),
      gitRebaseContinue: () => access.gitRebaseContinue(),
      gitRebaseSkip: () => access.gitRebaseSkip(),
      gitRebaseAbort: () => access.gitRebaseAbort(),
      gitReset: () => access.gitReset("abc1234", "hard"),
      gitFileBlame: () => access.gitFileBlame("a.ts"),
      gitFileHistory: () => access.gitFileHistory("a.ts", 5),
      gitBisectStatus: () => access.gitBisectStatus(),
      gitBisectStart: () => access.gitBisectStart("HEAD", "abc1234"),
      gitBisectMark: () => access.gitBisectMark("skip"),
      gitBisectReset: () => access.gitBisectReset(),
      gitWorktreeList: () => access.gitWorktreeList(),
      gitWorktreeAdd: () => access.gitWorktreeAdd("../tree", "topic", true),
      gitWorktreeRemove: () => access.gitWorktreeRemove("../tree", true),
      gitSubmodulesList: () => access.gitSubmodulesList(),
      gitSubmodulesUpdate: () => access.gitSubmodulesUpdate(false),
      gitLfsStatus: () => access.gitLfsStatus(),
      gitLfsPull: () => access.gitLfsPull(),
      gitLfsTrack: () => access.gitLfsTrack("*.psd"),
      gitLostCommits: () => access.gitLostCommits(5),
      gitRecoverCommit: () => access.gitRecoverCommit("abc1234", "found"),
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
