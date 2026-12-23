import type { GitConflictChange, GitConflictFile } from "@misty/ui";
import type { GitCommitChange, GitCommitState } from "@/features/agents/project_repository";
import { invoke } from "@/native/invoke";
import { parseRemoteFolder } from "@/shared/lib/remote_folder";
import { sendDeviceProjectCall, sshProblem } from "./remote_project_transport";
import type { ProjectRunRequest, ProjectRunResponse } from "./project_runs";
import type {
  ProjectChangeRequest,
  ProjectChangeResponse,
  ProjectCommitOutcome,
  ProjectItemChange,
  ProjectItemReceipt,
} from "./project_access_changes";

export type ProjectTarget =
  | { kind: "local"; account: string; root: string }
  | { kind: "device"; account: string; deviceId: string; root: string }
  | { kind: "ssh"; account: string; remote: string; root: string };

export interface ProjectDirEntry {
  name: string;
  isDir: boolean;
  size: number;
  mtimeMs: number;
  ignored?: boolean;
  mutationRevision?: string;
}

export interface ProjectFileContent {
  kind: "text" | "image" | "binary";
  text?: string | null;
  size: number;
  mtimeMs: number;
  truncated: boolean;
  revision?: string;
}

export interface ProjectIndexEntry {
  rel: string;
  name: string;
  isDir: boolean;
}

export interface ProjectSearchOptions {
  caseSensitive?: boolean;
  wholeWord?: boolean;
  regex?: boolean;
  include?: string;
  exclude?: string;
}

export interface ProjectSearchHit {
  path: string;
  line: number;
  text: string;
  column?: number;
  highlight?: [number, number];
}

export interface ProjectGitAvailability {
  installed: boolean;
  version?: string;
  installSteps?: string;
}

export interface ProjectGitStatusEntry {
  path: string;
  status: string;
  staged: boolean;
  unstaged: boolean;
  untracked: boolean;
  conflicted: boolean;
}

/** The action Git is in the middle of. */
export type ProjectGitUnfinished = "merge" | "rebase" | "cherry-pick" | "revert";

export interface ProjectGitStatusSnapshot {
  branch: string;
  upstream?: string;
  ahead: number;
  behind: number;
  headOid?: string | null;
  /** Where the opened folder sits inside the repository. Every path starts at the repository. */
  prefix: string;
  hasRemotes: boolean;
  unfinished?: ProjectGitUnfinished;
  entries: ProjectGitStatusEntry[];
}

export interface ProjectGitCommitSummary {
  sha: string;
  shortSha: string;
  subject: string;
  author: string;
  dateIso: string;
  parentIds: string[];
  decorations: string;
  body: string;
}

export interface ProjectGitBranchInfo {
  name: string;
  localName: string;
  remote: boolean;
  current: boolean;
  /** Checked out in another worktree. */
  occupied: boolean;
  oid: string;
  upstream?: string;
  committedAt?: number;
}

export interface ProjectGitBranchesSnapshot {
  current: string | null;
  upstream: string | null;
  head: string;
  branches: ProjectGitBranchInfo[];
}

export interface ProjectGitRecoveryPoint {
  id: string;
  action: string;
  createdAtMs: number;
  branch?: string;
  headOid: string;
}

export interface ProjectGitActionPreview {
  title: string;
  summary: string;
  affectedCommits: string[];
  warnings: string[];
  createsRecoveryPoint: boolean;
  /** Undo writes files, so unsaved edits have to be settled first. */
  changesFiles: boolean;
  /** Why the action can't run right now. */
  blocked?: string;
  /** Goes back with the action, so it stops when things moved on since the preview. */
  token?: string;
}

export type ProjectGitPreviewRequest =
  | { kind: "amend"; stageAll?: boolean }
  | {
      kind: "merge";
      source: string;
      into?: string | null;
      noFf?: boolean;
      squash?: boolean;
    }
  | { kind: "deleteBranch"; name: string; force?: boolean }
  | { kind: "renameBranch"; oldName: string; newName: string }
  | { kind: "deleteTag"; name: string }
  | { kind: "removeRemote"; name: string }
  | { kind: "dropStash"; index: number }
  | { kind: "forcePush"; remote?: string | null; branch?: string | null }
  | { kind: "reset"; target: string; mode: "soft" | "mixed" | "hard" }
  | { kind: "rebase"; onto: string; branch?: string | null }
  | { kind: "cherryPick"; sha: string }
  | { kind: "revert"; sha: string }
  | { kind: "bisectStart"; bad: string; good: string }
  | { kind: "worktreeAdd"; path: string; branch: string; createBranch?: boolean }
  | { kind: "worktreeRemove"; path: string; force?: boolean }
  | { kind: "undo"; id: string };

export interface ProjectGitMutationResult {
  sha?: string;
  recoveryPoint?: ProjectGitRecoveryPoint;
  outcome?: string;
  conflictedFiles: string[];
  /** Git waits for the person to resolve something, then continue or stop. */
  paused: boolean;
}

export interface ProjectGitStashEntry {
  index: number;
  oid: string;
  message: string;
  dateIso: string;
}

export interface ProjectGitTagInfo {
  name: string;
  oid: string;
  targetOid: string;
  annotated: boolean;
  message: string;
  dateIso: string;
}

export interface ProjectGitRemoteInfo {
  name: string;
  fetchUrl: string;
  pushUrl: string;
}

export interface ProjectGitFileDiffDetail {
  path: string;
  /** Where the opened folder sits inside the repository. */
  prefix: string;
  before: string | null;
  after: string | null;
  patch: string;
}

export interface ProjectGitRebaseStep {
  sha: string;
  shortSha: string;
  subject: string;
  author: string;
  /** The whole message, to start a reword from. */
  message: string;
  action: "pick" | "reword" | "edit" | "squash" | "fixup" | "drop";
  newMessage?: string;
}

export interface ProjectGitRebaseStatus {
  active: boolean;
  onto: string | null;
  originalBranch: string | null;
  remaining: number;
  recoveryId: string | null;
  pausedReason: string | null;
  conflictedFiles: string[];
}

export interface ProjectGitBlameLine {
  line: number;
  sha: string;
  shortSha: string;
  author: string;
  authorTime: number;
  summary: string;
}

export interface ProjectGitBisectStatus {
  active: boolean;
  currentSha: string | null;
  currentSubject: string | null;
  logLines: string[];
  /** What to do next, or the commit that was found. */
  message: string | null;
  /** The first bad commit, once the search is over. */
  culprit: string | null;
}

export interface ProjectGitWorktreeItem {
  path: string;
  head: string;
  branch: string | null;
  bare: boolean;
  detached: boolean;
  main: boolean;
}

export interface ProjectGitSubmoduleItem {
  path: string;
  sha: string;
  status: string;
  describe: string | null;
}

export interface ProjectGitLfsStatus {
  installed: boolean;
  version: string | null;
  trackedPatterns: string[];
  files: string[];
  installHint: string | null;
}

export interface ProjectGitLostCommit {
  sha: string;
  shortSha: string;
  subject: string;
  author: string;
  dateIso: string;
  source: "reflog" | "dangling";
  reflogAction?: string;
}

export interface ProjectGitCommitFileChange {
  path: string;
  previousPath?: string;
  status: string;
  added: number;
  removed: number;
}

export interface ProjectGitCommitDetail {
  sha: string;
  shortSha: string;
  subject: string;
  author: string;
  dateIso: string;
  parentIds: string[];
  decorations: string;
  body: string;
  patch: string;
  /** Where the opened folder sits inside the repository. */
  prefix: string;
  files: ProjectGitCommitFileChange[];
}

/** Everything a review shows of a checkout, with its new files. */
export interface ProjectGitReview {
  /** What the changes are compared with. */
  label: string;
  /** The branch this repository's work goes into. */
  base: string;
  patch: string;
}

export interface ProjectBytes {
  base64: string;
  size: number;
  /** Changes when the file does. */
  version: string;
}

export type ProjectRequest =
  | { op: "listDir"; relative?: string }
  | { op: "readFile"; relative: string }
  | {
      op: "writeFile";
      relative: string;
      expected?: string | null;
      /** The revision the text was read at, in place of the old text. */
      expectedRevision?: string;
      content: string;
    }
  | { op: "readBytes"; relative: string; offset?: number; length?: number }
  /** Answers when the file differs from a revision, or after some seconds. */
  | { op: "waitForChange"; relative: string; revision: string }
  | ProjectRunRequest
  /** Puts an item in that computer's Trash. */
  | { op: "trashEntry"; relative: string; expected?: string }
  | { op: "createFile"; relative: string; content?: string }
  | { op: "createFolder"; relative: string }
  | { op: "renameEntry"; from: string; to: string; expected?: string }
  | { op: "deleteEntry"; relative: string }
  | { op: "indexFiles" }
  | { op: "searchText"; query: string; options?: ProjectSearchOptions }
  | { op: "gitAvailability" }
  | { op: "gitStatus" }
  | {
      op: "gitCommits";
      limit?: number;
      offset?: number;
      all?: boolean;
      anchor?: string | null;
      search?: string | null;
    }
  | { op: "gitBranches" }
  | { op: "gitStage"; paths: string[] }
  | { op: "gitUnstage"; paths: string[] }
  | {
      op: "gitCommit";
      message: string;
      selection?: "staged" | "all" | null;
      signed?: boolean;
    }
  | { op: "gitPull" }
  | { op: "gitDiscard"; path: string; untracked?: boolean }
  | { op: "gitWorkingDiff"; scope?: string }
  | { op: "gitReview"; scope?: string; base?: string | null }
  | { op: "gitCommitDiff"; sha: string; parentNumber?: number | null }
  | { op: "gitCommitDetails"; sha: string; parentNumber?: number | null }
  | { op: "gitFileDiff"; path: string; staged?: boolean }
  | { op: "gitSwitchBranch"; name: string; create?: boolean }
  | { op: "gitBranchCreate"; name: string; startPoint?: string | null; checkout?: boolean }
  | { op: "gitBranchRename"; oldName: string; newName: string }
  | { op: "gitBranchDelete"; name: string; force?: boolean }
  | { op: "gitCommitAmend"; message?: string | null; stageAll?: boolean }
  | { op: "gitFetch"; remote?: string | null; prune?: boolean }
  | { op: "gitMerge"; source: string; into?: string | null; noFf?: boolean; squash?: boolean }
  | { op: "gitCherryPick"; sha: string }
  | { op: "gitRevert"; sha: string }
  | { op: "gitContinue" }
  | { op: "gitStop" }
  | { op: "gitStashList" }
  | { op: "gitStashSave"; message?: string | null; includeUntracked?: boolean }
  | { op: "gitStashApply"; index: number; oid?: string | null; pop?: boolean }
  | { op: "gitStashDrop"; index: number; oid?: string | null }
  | { op: "gitTagsList" }
  | { op: "gitTagCreate"; name: string; target?: string | null; message?: string | null }
  | { op: "gitTagDelete"; name: string }
  | { op: "gitTagPush"; name: string; remote?: string | null }
  | { op: "gitRemotesList" }
  | { op: "gitRemoteAdd"; name: string; url: string }
  | { op: "gitRemoteRename"; oldName: string; newName: string }
  | { op: "gitRemoteRemove"; name: string }
  | {
      op: "gitPushSafe";
      remote?: string | null;
      branch?: string | null;
      forceWithLease?: boolean;
      expectedRemoteSha?: string | null;
      setUpstream?: boolean;
    }
  | { op: "gitPreviewAction"; preview: ProjectGitPreviewRequest }
  | { op: "gitRecoveryList" }
  | { op: "gitRecoveryUndo"; id: string; token?: string | null }
  | { op: "gitRebasePlan"; onto: string; branch?: string | null }
  | { op: "gitRebaseStatus" }
  | {
      op: "gitRebaseStart";
      onto: string;
      branch?: string | null;
      steps?: ProjectGitRebaseStep[];
    }
  | { op: "gitRebaseContinue" }
  | { op: "gitRebaseSkip" }
  | { op: "gitRebaseAbort" }
  | { op: "gitReset"; target: string; mode: "soft" | "mixed" | "hard" }
  | { op: "gitFileBlame"; relative: string }
  | { op: "gitFileHistory"; relative: string; limit?: number }
  | { op: "gitBisectStatus" }
  | { op: "gitBisectStart"; bad: string; good: string }
  | { op: "gitBisectMark"; verdict: "good" | "bad" | "skip" }
  | { op: "gitBisectReset" }
  | { op: "gitWorktreeList" }
  | { op: "gitWorktreeAdd"; path: string; branch: string; createBranch?: boolean }
  | { op: "gitWorktreeRemove"; path: string; force?: boolean }
  | { op: "gitSubmodulesList" }
  | { op: "gitSubmodulesUpdate"; init?: boolean }
  | { op: "gitLfsStatus" }
  | { op: "gitLfsPull" }
  | { op: "gitLfsTrack"; pattern: string }
  | { op: "gitLostCommits"; limit?: number }
  | { op: "gitRecoverCommit"; sha: string; branchName: string }
  | ProjectChangeRequest;

export type ProjectResponse =
  | { kind: "dirEntries"; data: ProjectDirEntry[] }
  | { kind: "fileContent"; data: ProjectFileContent }
  | { kind: "revision"; data: { revision: string } }
  | { kind: "ok" }
  | { kind: "bytes"; data: ProjectBytes }
  | { kind: "changed"; data: { changed: boolean } }
  | ProjectRunResponse
  | ProjectChangeResponse
  | { kind: "index"; data: ProjectIndexEntry[] }
  | { kind: "searchHits"; data: ProjectSearchHit[] }
  | { kind: "gitAvailability"; data: ProjectGitAvailability }
  | { kind: "gitStatus"; data: ProjectGitStatusSnapshot }
  | { kind: "gitCommits"; data: ProjectGitCommitSummary[] }
  | { kind: "gitBranches"; data: ProjectGitBranchesSnapshot }
  | { kind: "diff"; data: { patch: string } }
  | { kind: "gitReview"; data: ProjectGitReview }
  | { kind: "gitCommitDetail"; data: ProjectGitCommitDetail }
  | { kind: "gitFileDiff"; data: ProjectGitFileDiffDetail }
  | { kind: "gitMutation"; data: ProjectGitMutationResult }
  | { kind: "gitStashes"; data: ProjectGitStashEntry[] }
  | { kind: "gitTags"; data: ProjectGitTagInfo[] }
  | { kind: "gitRemotes"; data: ProjectGitRemoteInfo[] }
  | { kind: "gitPreview"; data: ProjectGitActionPreview }
  | { kind: "gitRecoveryPoints"; data: ProjectGitRecoveryPoint[] }
  | { kind: "gitRebasePlan"; data: ProjectGitRebaseStep[] }
  | { kind: "gitRebaseStatus"; data: ProjectGitRebaseStatus }
  | { kind: "gitBlame"; data: ProjectGitBlameLine[] }
  | { kind: "gitBisect"; data: ProjectGitBisectStatus }
  | { kind: "gitWorktrees"; data: ProjectGitWorktreeItem[] }
  | { kind: "gitSubmodules"; data: ProjectGitSubmoduleItem[] }
  | { kind: "gitLfs"; data: ProjectGitLfsStatus }
  | { kind: "gitLostCommits"; data: ProjectGitLostCommit[] }
  | { kind: "text"; data: { text: string } };

/** Where a project is. A folder's own address says it, before the host kept for its repository. */
export function resolveProjectTarget(
  executionHostId: string | null | undefined,
  account: string,
  root: string,
): ProjectTarget {
  const elsewhere = parseRemoteFolder(root);
  if (elsewhere) {
    executionHostId = elsewhere.hostId;
    root = elsewhere.path;
  }
  if (!executionHostId) return { kind: "local", account, root };
  if (executionHostId.startsWith("device:")) {
    return {
      kind: "device",
      account,
      deviceId: executionHostId.slice("device:".length),
      root,
    };
  }
  if (executionHostId.startsWith("ssh:")) {
    return {
      kind: "ssh",
      account,
      remote: executionHostId.slice("ssh:".length),
      root,
    };
  }
  return { kind: "local", account, root };
}

export async function callProjectAccess(
  target: ProjectTarget,
  request: ProjectRequest,
): Promise<ProjectResponse> {
  if (target.kind === "device") {
    return sendDeviceProjectCall(target.deviceId, target.root, request);
  }
  try {
    return await invoke<ProjectResponse>("project_access_call", { target, request });
  } catch (error) {
    throw target.kind === "ssh" ? sshProblem(target.remote, error) : error;
  }
}

function expectKind<K extends ProjectResponse["kind"]>(
  response: ProjectResponse,
  kind: K,
): Extract<ProjectResponse, { kind: K }> {
  if (response.kind !== kind) {
    throw new Error(`Unexpected project access response kind: ${response.kind}`);
  }
  return response as Extract<ProjectResponse, { kind: K }>;
}

/** Single typed access client for local, Misty-host, and SSH projects. */
export function createProjectAccess(target: ProjectTarget) {
  return {
    target,
    async listDir(relative = ""): Promise<ProjectDirEntry[]> {
      return expectKind(await callProjectAccess(target, { op: "listDir", relative }), "dirEntries")
        .data;
    },
    async readFile(relative: string): Promise<ProjectFileContent> {
      return expectKind(
        await callProjectAccess(target, { op: "readFile", relative }),
        "fileContent",
      ).data;
    },
    async writeFile(relative: string, expected: string | null, content: string): Promise<string> {
      return expectKind(
        await callProjectAccess(target, { op: "writeFile", relative, expected, content }),
        "revision",
      ).data.revision;
    },
    async createFile(relative: string, content = ""): Promise<void> {
      expectKind(await callProjectAccess(target, { op: "createFile", relative, content }), "ok");
    },
    async createFolder(relative: string): Promise<void> {
      expectKind(await callProjectAccess(target, { op: "createFolder", relative }), "ok");
    },
    /** Saves text that was read at a revision. Sending it twice is fine. */
    async saveFile(relative: string, expectedRevision: string, content: string): Promise<string> {
      return expectKind(
        await callProjectAccess(target, { op: "writeFile", relative, expectedRevision, content }),
        "revision",
      ).data.revision;
    },
    async readBytes(relative: string, offset = 0, length?: number): Promise<ProjectBytes> {
      return expectKind(
        await callProjectAccess(target, { op: "readBytes", relative, offset, length }),
        "bytes",
      ).data;
    },
    async waitForChange(relative: string, revision: string): Promise<boolean> {
      return expectKind(
        await callProjectAccess(target, { op: "waitForChange", relative, revision }),
        "changed",
      ).data.changed;
    },
    async waitForRuns(after?: string) {
      const request = { op: "waitForRuns", after } as const;
      return expectKind(await callProjectAccess(target, request), "runSteps").data;
    },
    async runFiles(runId: string, paths: string[], ended: boolean) {
      const request = { op: "runFiles", runId, paths, ended } as const;
      return expectKind(await callProjectAccess(target, request), "runFiles").data;
    },
    async trashEntry(relative: string, expected?: string): Promise<void> {
      expectKind(await callProjectAccess(target, { op: "trashEntry", relative, expected }), "ok");
    },
    async renameEntry(from: string, to: string, expected?: string): Promise<void> {
      expectKind(await callProjectAccess(target, { op: "renameEntry", from, to, expected }), "ok");
    },
    async deleteEntry(relative: string): Promise<void> {
      expectKind(await callProjectAccess(target, { op: "deleteEntry", relative }), "ok");
    },
    async indexFiles(): Promise<ProjectIndexEntry[]> {
      return expectKind(await callProjectAccess(target, { op: "indexFiles" }), "index").data;
    },
    async searchText(query: string, options?: ProjectSearchOptions): Promise<ProjectSearchHit[]> {
      return expectKind(
        await callProjectAccess(target, { op: "searchText", query, options }),
        "searchHits",
      ).data;
    },
    async gitAvailability(): Promise<ProjectGitAvailability> {
      return expectKind(
        await callProjectAccess(target, { op: "gitAvailability" }),
        "gitAvailability",
      ).data;
    },
    async gitStatus(): Promise<ProjectGitStatusSnapshot> {
      return expectKind(await callProjectAccess(target, { op: "gitStatus" }), "gitStatus").data;
    },
    async gitCommits(opts?: {
      limit?: number;
      offset?: number;
      all?: boolean;
      anchor?: string | null;
      search?: string | null;
    }): Promise<ProjectGitCommitSummary[]> {
      return expectKind(
        await callProjectAccess(target, {
          op: "gitCommits",
          limit: opts?.limit ?? 100,
          offset: opts?.offset ?? 0,
          all: opts?.all ?? false,
          anchor: opts?.anchor ?? null,
          search: opts?.search ?? null,
        }),
        "gitCommits",
      ).data;
    },
    async gitBranches(): Promise<ProjectGitBranchesSnapshot> {
      return expectKind(await callProjectAccess(target, { op: "gitBranches" }), "gitBranches").data;
    },
    async gitStage(paths: string[]): Promise<void> {
      expectKind(await callProjectAccess(target, { op: "gitStage", paths }), "ok");
    },
    async gitUnstage(paths: string[]): Promise<void> {
      expectKind(await callProjectAccess(target, { op: "gitUnstage", paths }), "ok");
    },
    /** Commits with the person's own hooks and signing. Push separately with `gitPushSafe`. */
    async gitCommit(
      message: string,
      opts?: { selection?: "staged" | "all" | null; signed?: boolean },
    ): Promise<string> {
      return expectKind(
        await callProjectAccess(target, {
          op: "gitCommit",
          message,
          selection: opts?.selection ?? null,
          signed: opts?.signed ?? false,
        }),
        "text",
      ).data.text;
    },
    /** Brings in the upstream's commits. Fails when both sides have new ones. */
    async gitPull(): Promise<string> {
      return expectKind(await callProjectAccess(target, { op: "gitPull" }), "text").data.text;
    },
    /** Throws away one file's unstaged changes, or deletes one untracked file. */
    async gitDiscard(path: string, untracked = false): Promise<string> {
      return expectKind(
        await callProjectAccess(target, { op: "gitDiscard", path, untracked }),
        "text",
      ).data.text;
    },
    async gitWorkingDiff(scope = "all"): Promise<string> {
      return expectKind(await callProjectAccess(target, { op: "gitWorkingDiff", scope }), "diff")
        .data.patch;
    },
    async gitReview(scope = "all", base?: string | null): Promise<ProjectGitReview> {
      return expectKind(
        await callProjectAccess(target, { op: "gitReview", scope, base }),
        "gitReview",
      ).data;
    },
    async gitCommitDiff(sha: string, parentNumber?: number | null): Promise<string> {
      return expectKind(
        await callProjectAccess(target, { op: "gitCommitDiff", sha, parentNumber }),
        "diff",
      ).data.patch;
    },
    async gitCommitDetails(
      sha: string,
      parentNumber?: number | null,
    ): Promise<ProjectGitCommitDetail> {
      return expectKind(
        await callProjectAccess(target, { op: "gitCommitDetails", sha, parentNumber }),
        "gitCommitDetail",
      ).data;
    },
    async gitFileDiff(path: string, staged = false): Promise<ProjectGitFileDiffDetail> {
      return expectKind(
        await callProjectAccess(target, { op: "gitFileDiff", path, staged }),
        "gitFileDiff",
      ).data;
    },
    async gitSwitchBranch(name: string, create = false): Promise<void> {
      expectKind(await callProjectAccess(target, { op: "gitSwitchBranch", name, create }), "ok");
    },
    async gitBranchCreate(
      name: string,
      startPoint?: string | null,
      checkout = true,
    ): Promise<void> {
      expectKind(
        await callProjectAccess(target, { op: "gitBranchCreate", name, startPoint, checkout }),
        "ok",
      );
    },
    async gitBranchRename(oldName: string, newName: string): Promise<ProjectGitMutationResult> {
      return expectKind(
        await callProjectAccess(target, { op: "gitBranchRename", oldName, newName }),
        "gitMutation",
      ).data;
    },
    async gitBranchDelete(name: string, force = false): Promise<ProjectGitMutationResult> {
      return expectKind(
        await callProjectAccess(target, { op: "gitBranchDelete", name, force }),
        "gitMutation",
      ).data;
    },
    async gitCommitAmend(
      message?: string | null,
      stageAll = false,
    ): Promise<ProjectGitMutationResult> {
      return expectKind(
        await callProjectAccess(target, { op: "gitCommitAmend", message, stageAll }),
        "gitMutation",
      ).data;
    },
    async gitFetch(remote?: string | null, prune = false): Promise<void> {
      expectKind(await callProjectAccess(target, { op: "gitFetch", remote, prune }), "ok");
    },
    async gitMerge(
      source: string,
      opts?: { into?: string | null; noFf?: boolean; squash?: boolean },
    ): Promise<ProjectGitMutationResult> {
      return expectKind(
        await callProjectAccess(target, {
          op: "gitMerge",
          source,
          into: opts?.into ?? null,
          noFf: opts?.noFf ?? false,
          squash: opts?.squash ?? false,
        }),
        "gitMutation",
      ).data;
    },
    async gitCherryPick(sha: string): Promise<ProjectGitMutationResult> {
      return expectKind(
        await callProjectAccess(target, { op: "gitCherryPick", sha }),
        "gitMutation",
      ).data;
    },
    async gitRevert(sha: string): Promise<ProjectGitMutationResult> {
      return expectKind(await callProjectAccess(target, { op: "gitRevert", sha }), "gitMutation")
        .data;
    },
    /** Finishes the merge, rebase, cherry-pick or revert in progress. */
    async gitContinue(): Promise<ProjectGitMutationResult> {
      return expectKind(await callProjectAccess(target, { op: "gitContinue" }), "gitMutation").data;
    },
    /** Stops the action in progress and goes back to where it started. */
    async gitStop(): Promise<ProjectGitMutationResult> {
      return expectKind(await callProjectAccess(target, { op: "gitStop" }), "gitMutation").data;
    },
    async gitStashList(): Promise<ProjectGitStashEntry[]> {
      return expectKind(await callProjectAccess(target, { op: "gitStashList" }), "gitStashes").data;
    },
    async gitStashSave(
      message?: string | null,
      includeUntracked = false,
    ): Promise<ProjectGitMutationResult> {
      return expectKind(
        await callProjectAccess(target, { op: "gitStashSave", message, includeUntracked }),
        "gitMutation",
      ).data;
    },
    /** `oid` names the stash the person picked, in case the list moved. */
    async gitStashApply(
      index: number,
      pop = false,
      oid?: string | null,
    ): Promise<ProjectGitMutationResult> {
      return expectKind(
        await callProjectAccess(target, { op: "gitStashApply", index, oid, pop }),
        "gitMutation",
      ).data;
    },
    async gitStashDrop(index: number, oid?: string | null): Promise<ProjectGitMutationResult> {
      return expectKind(
        await callProjectAccess(target, { op: "gitStashDrop", index, oid }),
        "gitMutation",
      ).data;
    },
    async gitTagsList(): Promise<ProjectGitTagInfo[]> {
      return expectKind(await callProjectAccess(target, { op: "gitTagsList" }), "gitTags").data;
    },
    async gitTagCreate(
      name: string,
      targetRev?: string | null,
      message?: string | null,
    ): Promise<void> {
      expectKind(
        await callProjectAccess(target, {
          op: "gitTagCreate",
          name,
          target: targetRev,
          message,
        }),
        "ok",
      );
    },
    async gitTagDelete(name: string): Promise<ProjectGitMutationResult> {
      return expectKind(
        await callProjectAccess(target, { op: "gitTagDelete", name }),
        "gitMutation",
      ).data;
    },
    async gitTagPush(name: string, remote?: string | null): Promise<ProjectGitMutationResult> {
      return expectKind(
        await callProjectAccess(target, { op: "gitTagPush", name, remote }),
        "gitMutation",
      ).data;
    },
    async gitRemotesList(): Promise<ProjectGitRemoteInfo[]> {
      return expectKind(await callProjectAccess(target, { op: "gitRemotesList" }), "gitRemotes")
        .data;
    },
    async gitRemoteAdd(name: string, url: string): Promise<void> {
      expectKind(await callProjectAccess(target, { op: "gitRemoteAdd", name, url }), "ok");
    },
    async gitRemoteRename(oldName: string, newName: string): Promise<void> {
      expectKind(
        await callProjectAccess(target, { op: "gitRemoteRename", oldName, newName }),
        "ok",
      );
    },
    async gitRemoteRemove(name: string): Promise<ProjectGitMutationResult> {
      return expectKind(
        await callProjectAccess(target, { op: "gitRemoteRemove", name }),
        "gitMutation",
      ).data;
    },
    /** A force push needs `expectedRemoteSha`, the token from its preview. */
    async gitPushSafe(opts?: {
      remote?: string | null;
      branch?: string | null;
      forceWithLease?: boolean;
      expectedRemoteSha?: string | null;
      setUpstream?: boolean;
    }): Promise<ProjectGitMutationResult> {
      return expectKind(
        await callProjectAccess(target, {
          op: "gitPushSafe",
          remote: opts?.remote ?? null,
          branch: opts?.branch ?? null,
          forceWithLease: opts?.forceWithLease ?? false,
          expectedRemoteSha: opts?.expectedRemoteSha ?? null,
          setUpstream: opts?.setUpstream ?? false,
        }),
        "gitMutation",
      ).data;
    },
    async gitPreviewAction(preview: ProjectGitPreviewRequest): Promise<ProjectGitActionPreview> {
      return expectKind(
        await callProjectAccess(target, { op: "gitPreviewAction", preview }),
        "gitPreview",
      ).data;
    },
    async gitRecoveryList(): Promise<ProjectGitRecoveryPoint[]> {
      return expectKind(
        await callProjectAccess(target, { op: "gitRecoveryList" }),
        "gitRecoveryPoints",
      ).data;
    },
    /** `token` comes from the undo preview, and is needed when the branch has newer commits. */
    async gitRecoveryUndo(id: string, token?: string | null): Promise<ProjectGitMutationResult> {
      return expectKind(
        await callProjectAccess(target, { op: "gitRecoveryUndo", id, token }),
        "gitMutation",
      ).data;
    },
    async gitRebasePlan(onto: string, branch?: string | null): Promise<ProjectGitRebaseStep[]> {
      return expectKind(
        await callProjectAccess(target, { op: "gitRebasePlan", onto, branch }),
        "gitRebasePlan",
      ).data;
    },
    async gitRebaseStatus(): Promise<ProjectGitRebaseStatus> {
      return expectKind(
        await callProjectAccess(target, { op: "gitRebaseStatus" }),
        "gitRebaseStatus",
      ).data;
    },
    async gitRebaseStart(
      onto: string,
      steps: ProjectGitRebaseStep[] = [],
      branch?: string | null,
    ): Promise<ProjectGitMutationResult> {
      return expectKind(
        await callProjectAccess(target, { op: "gitRebaseStart", onto, branch, steps }),
        "gitMutation",
      ).data;
    },
    async gitRebaseContinue(): Promise<ProjectGitMutationResult> {
      return expectKind(await callProjectAccess(target, { op: "gitRebaseContinue" }), "gitMutation")
        .data;
    },
    async gitRebaseSkip(): Promise<ProjectGitMutationResult> {
      return expectKind(await callProjectAccess(target, { op: "gitRebaseSkip" }), "gitMutation")
        .data;
    },
    async gitRebaseAbort(): Promise<ProjectGitMutationResult> {
      return expectKind(await callProjectAccess(target, { op: "gitRebaseAbort" }), "gitMutation")
        .data;
    },
    async gitReset(
      rev: string,
      mode: "soft" | "mixed" | "hard",
    ): Promise<ProjectGitMutationResult> {
      return expectKind(
        await callProjectAccess(target, { op: "gitReset", target: rev, mode }),
        "gitMutation",
      ).data;
    },
    async gitFileBlame(relative: string): Promise<ProjectGitBlameLine[]> {
      return expectKind(
        await callProjectAccess(target, { op: "gitFileBlame", relative }),
        "gitBlame",
      ).data;
    },
    async gitFileHistory(relative: string, limit = 100): Promise<ProjectGitCommitSummary[]> {
      return expectKind(
        await callProjectAccess(target, { op: "gitFileHistory", relative, limit }),
        "gitCommits",
      ).data;
    },
    async gitBisectStatus(): Promise<ProjectGitBisectStatus> {
      return expectKind(await callProjectAccess(target, { op: "gitBisectStatus" }), "gitBisect")
        .data;
    },
    async gitBisectStart(bad: string, good: string): Promise<ProjectGitBisectStatus> {
      return expectKind(
        await callProjectAccess(target, { op: "gitBisectStart", bad, good }),
        "gitBisect",
      ).data;
    },
    async gitBisectMark(verdict: "good" | "bad" | "skip"): Promise<ProjectGitBisectStatus> {
      return expectKind(
        await callProjectAccess(target, { op: "gitBisectMark", verdict }),
        "gitBisect",
      ).data;
    },
    async gitBisectReset(): Promise<ProjectGitBisectStatus> {
      return expectKind(await callProjectAccess(target, { op: "gitBisectReset" }), "gitBisect")
        .data;
    },
    async gitWorktreeList(): Promise<ProjectGitWorktreeItem[]> {
      return expectKind(await callProjectAccess(target, { op: "gitWorktreeList" }), "gitWorktrees")
        .data;
    },
    async gitWorktreeAdd(path: string, branch: string, createBranch = false): Promise<void> {
      expectKind(
        await callProjectAccess(target, { op: "gitWorktreeAdd", path, branch, createBranch }),
        "ok",
      );
    },
    async gitWorktreeRemove(path: string, force = false): Promise<ProjectGitMutationResult> {
      return expectKind(
        await callProjectAccess(target, { op: "gitWorktreeRemove", path, force }),
        "gitMutation",
      ).data;
    },
    async gitSubmodulesList(): Promise<ProjectGitSubmoduleItem[]> {
      return expectKind(
        await callProjectAccess(target, { op: "gitSubmodulesList" }),
        "gitSubmodules",
      ).data;
    },
    async gitSubmodulesUpdate(init = true): Promise<string> {
      return expectKind(
        await callProjectAccess(target, { op: "gitSubmodulesUpdate", init }),
        "text",
      ).data.text;
    },
    async gitLfsStatus(): Promise<ProjectGitLfsStatus> {
      return expectKind(await callProjectAccess(target, { op: "gitLfsStatus" }), "gitLfs").data;
    },
    async gitLfsPull(): Promise<string> {
      return expectKind(await callProjectAccess(target, { op: "gitLfsPull" }), "text").data.text;
    },
    async gitLfsTrack(pattern: string): Promise<string> {
      return expectKind(await callProjectAccess(target, { op: "gitLfsTrack", pattern }), "text")
        .data.text;
    },
    async gitLostCommits(limit = 60): Promise<ProjectGitLostCommit[]> {
      return expectKind(
        await callProjectAccess(target, { op: "gitLostCommits", limit }),
        "gitLostCommits",
      ).data;
    },
    async gitRecoverCommit(sha: string, branchName: string): Promise<ProjectGitMutationResult> {
      return expectKind(
        await callProjectAccess(target, { op: "gitRecoverCommit", sha, branchName }),
        "gitMutation",
      ).data;
    },
    async gitConflict(path: string): Promise<GitConflictFile | null> {
      return expectKind(await callProjectAccess(target, { op: "gitConflict", path }), "gitConflict")
        .data;
    },
    /** Answers with the saved file, or nothing once it is resolved. */
    async gitResolveConflict(
      path: string,
      expected: string,
      resolution: GitConflictChange,
    ): Promise<GitConflictFile | null> {
      const request = { op: "gitResolveConflict", path, expected, resolution } as const;
      return expectKind(await callProjectAccess(target, request), "gitConflict").data;
    },
    async gitCommitState(): Promise<GitCommitState> {
      return expectKind(await callProjectAccess(target, { op: "gitCommitState" }), "gitCommitState")
        .data;
    },
    async gitCommitAction(
      expected: GitCommitState,
      change: GitCommitChange,
    ): Promise<ProjectCommitOutcome> {
      const request = { op: "gitCommitAction", expected, change } as const;
      return expectKind(await callProjectAccess(target, request), "gitCommitOutcome").data;
    },
    async changeItems(change: ProjectItemChange): Promise<ProjectItemReceipt> {
      return expectKind(
        await callProjectAccess(target, { op: "changeItems", change }),
        "itemsChanged",
      ).data;
    },
    /** A pull request or issue command, with the sign-in the project's computer has. */
    async forge(command: string, args: Record<string, unknown>): Promise<unknown> {
      return expectKind(await callProjectAccess(target, { op: "forge", command, args }), "forge")
        .data;
    },
  };
}

export type ProjectAccessClient = ReturnType<typeof createProjectAccess>;
