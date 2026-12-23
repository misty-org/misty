import { invoke } from "@/native/invoke";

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

export interface ProjectGitStatusSnapshot {
  branch: string;
  upstream?: string;
  ahead: number;
  behind: number;
  headOid?: string | null;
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

export interface ProjectGitSavedRef {
  refname: string;
  oid: string;
}

export interface ProjectGitRecoveryPoint {
  id: string;
  action: string;
  createdAtMs: number;
  branch?: string;
  headOid: string;
  stashOid?: string;
  savedRefs: ProjectGitSavedRef[];
}

export interface ProjectGitActionPreview {
  title: string;
  summary: string;
  affectedCommits: string[];
  warnings: string[];
  createsRecoveryPoint: boolean;
}

export type ProjectGitPreviewRequest =
  | { kind: "amend"; stageAll?: boolean }
  | { kind: "merge"; source: string; squash?: boolean }
  | { kind: "deleteBranch"; name: string; force?: boolean }
  | { kind: "renameBranch"; oldName: string; newName: string }
  | { kind: "deleteTag"; name: string }
  | { kind: "dropStash"; index: number }
  | { kind: "forcePush"; remote?: string | null; branch?: string | null }
  | { kind: "reset"; target: string; mode: string }
  | { kind: "rebase"; onto: string };

export interface ProjectGitMutationResult {
  sha?: string;
  recoveryPoint?: ProjectGitRecoveryPoint;
  outcome?: string;
  conflictedFiles: string[];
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
  before: string | null;
  after: string | null;
  patch: string;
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
  files: ProjectGitCommitFileChange[];
}

export type ProjectRequest =
  | { op: "listDir"; relative?: string }
  | { op: "readFile"; relative: string }
  | { op: "writeFile"; relative: string; expected?: string | null; content: string }
  | { op: "createFile"; relative: string; content?: string }
  | { op: "createFolder"; relative: string }
  | { op: "renameEntry"; from: string; to: string }
  | { op: "deleteEntry"; relative: string }
  | { op: "indexFiles" }
  | { op: "searchText"; query: string; options?: ProjectSearchOptions }
  | { op: "gitAvailability" }
  | { op: "gitStatus" }
  | { op: "gitCommits"; limit?: number; offset?: number; all?: boolean; anchor?: string | null }
  | { op: "gitBranches" }
  | { op: "gitStage"; paths: string[] }
  | { op: "gitUnstage"; paths: string[] }
  | { op: "gitWorkingDiff"; scope?: string }
  | { op: "gitCommitDiff"; sha: string; parentNumber?: number | null }
  | { op: "gitCommitDetails"; sha: string; parentNumber?: number | null }
  | { op: "gitFileDiff"; path: string; staged?: boolean }
  | { op: "gitSwitchBranch"; name: string; create?: boolean }
  | { op: "gitBranchCreate"; name: string; startPoint?: string | null; checkout?: boolean }
  | { op: "gitBranchRename"; oldName: string; newName: string }
  | { op: "gitBranchDelete"; name: string; force?: boolean }
  | { op: "gitCommitAmend"; message?: string | null; stageAll?: boolean }
  | { op: "gitFetch"; remote?: string | null; prune?: boolean }
  | { op: "gitMerge"; source: string; noFf?: boolean; squash?: boolean }
  | { op: "gitMergeAbort" }
  | { op: "gitStashList" }
  | { op: "gitStashSave"; message?: string | null; includeUntracked?: boolean }
  | { op: "gitStashApply"; index: number; pop?: boolean }
  | { op: "gitStashDrop"; index: number }
  | { op: "gitTagsList" }
  | { op: "gitTagCreate"; name: string; target?: string | null; message?: string | null }
  | { op: "gitTagDelete"; name: string }
  | { op: "gitRemotesList" }
  | { op: "gitRemoteAdd"; name: string; url: string }
  | { op: "gitRemoteRename"; oldName: string; newName: string }
  | { op: "gitRemoteRemove"; name: string }
  | {
      op: "gitPushSafe";
      remote?: string | null;
      branch?: string | null;
      forceWithLease?: boolean;
      setUpstream?: boolean;
    }
  | { op: "gitPreviewAction"; preview: ProjectGitPreviewRequest }
  | { op: "gitRecoveryList" }
  | { op: "gitRecoveryUndo"; id: string };

export type ProjectResponse =
  | { kind: "dirEntries"; data: ProjectDirEntry[] }
  | { kind: "fileContent"; data: ProjectFileContent }
  | { kind: "revision"; data: { revision: string } }
  | { kind: "ok" }
  | { kind: "index"; data: ProjectIndexEntry[] }
  | { kind: "searchHits"; data: ProjectSearchHit[] }
  | { kind: "gitAvailability"; data: ProjectGitAvailability }
  | { kind: "gitStatus"; data: ProjectGitStatusSnapshot }
  | { kind: "gitCommits"; data: ProjectGitCommitSummary[] }
  | { kind: "gitBranches"; data: ProjectGitBranchesSnapshot }
  | { kind: "diff"; data: { patch: string } }
  | { kind: "gitCommitDetail"; data: ProjectGitCommitDetail }
  | { kind: "gitFileDiff"; data: ProjectGitFileDiffDetail }
  | { kind: "gitMutation"; data: ProjectGitMutationResult }
  | { kind: "gitStashes"; data: ProjectGitStashEntry[] }
  | { kind: "gitTags"; data: ProjectGitTagInfo[] }
  | { kind: "gitRemotes"; data: ProjectGitRemoteInfo[] }
  | { kind: "gitPreview"; data: ProjectGitActionPreview }
  | { kind: "gitRecoveryPoints"; data: ProjectGitRecoveryPoint[] }
  | { kind: "gitRecoveryRestored"; data: ProjectGitRecoveryPoint };

/** Resolves a workspace's execution host string into a typed ProjectTarget. */
export function resolveProjectTarget(
  executionHostId: string,
  account: string,
  root: string,
): ProjectTarget {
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
  return invoke<ProjectResponse>("project_access_call", { target, request });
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
      return expectKind(await callProjectAccess(target, { op: "readFile", relative }), "fileContent")
        .data;
    },
    async writeFile(
      relative: string,
      expected: string | null,
      content: string,
    ): Promise<string> {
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
    async renameEntry(from: string, to: string): Promise<void> {
      expectKind(await callProjectAccess(target, { op: "renameEntry", from, to }), "ok");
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
    }): Promise<ProjectGitCommitSummary[]> {
      return expectKind(
        await callProjectAccess(target, {
          op: "gitCommits",
          limit: opts?.limit ?? 100,
          offset: opts?.offset ?? 0,
          all: opts?.all ?? false,
          anchor: opts?.anchor ?? null,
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
    async gitWorkingDiff(scope = "all"): Promise<string> {
      return expectKind(
        await callProjectAccess(target, { op: "gitWorkingDiff", scope }),
        "diff",
      ).data.patch;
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
      opts?: { noFf?: boolean; squash?: boolean },
    ): Promise<ProjectGitMutationResult> {
      return expectKind(
        await callProjectAccess(target, {
          op: "gitMerge",
          source,
          noFf: opts?.noFf ?? false,
          squash: opts?.squash ?? false,
        }),
        "gitMutation",
      ).data;
    },
    async gitMergeAbort(): Promise<void> {
      expectKind(await callProjectAccess(target, { op: "gitMergeAbort" }), "ok");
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
    async gitStashApply(index: number, pop = false): Promise<ProjectGitMutationResult> {
      return expectKind(
        await callProjectAccess(target, { op: "gitStashApply", index, pop }),
        "gitMutation",
      ).data;
    },
    async gitStashDrop(index: number): Promise<ProjectGitMutationResult> {
      return expectKind(
        await callProjectAccess(target, { op: "gitStashDrop", index }),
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
    async gitRemoteRemove(name: string): Promise<void> {
      expectKind(await callProjectAccess(target, { op: "gitRemoteRemove", name }), "ok");
    },
    async gitPushSafe(opts?: {
      remote?: string | null;
      branch?: string | null;
      forceWithLease?: boolean;
      setUpstream?: boolean;
    }): Promise<ProjectGitMutationResult> {
      return expectKind(
        await callProjectAccess(target, {
          op: "gitPushSafe",
          remote: opts?.remote ?? null,
          branch: opts?.branch ?? null,
          forceWithLease: opts?.forceWithLease ?? false,
          setUpstream: opts?.setUpstream ?? false,
        }),
        "gitMutation",
      ).data;
    },
    async gitPreviewAction(
      preview: ProjectGitPreviewRequest,
    ): Promise<ProjectGitActionPreview> {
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
    async gitRecoveryUndo(id: string): Promise<ProjectGitRecoveryPoint> {
      return expectKind(
        await callProjectAccess(target, { op: "gitRecoveryUndo", id }),
        "gitRecoveryRestored",
      ).data;
    },
  };
}

export type ProjectAccessClient = ReturnType<typeof createProjectAccess>;
