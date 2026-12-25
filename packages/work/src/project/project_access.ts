import type { GitConflictChange, GitConflictFile } from "@misty/ui/review";
import type { GitCommitChange, GitCommitState } from "../git/repository_types";
import { parseRemoteFolder } from "./remote_folder";
import type {
  ProjectGitBlameLine,
  ProjectGitBranchesSnapshot,
  ProjectGitCommitSummary,
  ProjectGitRemoteInfo,
  ProjectGitReview,
  ProjectGitStatusSnapshot,
  ProjectGitWorktreeItem,
} from "./project_git_types";
import type { ProjectRunRequest, ProjectRunResponse } from "./project_runs";
import type {
  ProjectChangeRequest,
  ProjectChangeResponse,
  ProjectCommitOutcome,
  ProjectItemChange,
  ProjectItemReceipt,
} from "./project_access_changes";

export type * from "./project_git_types";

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
  | { op: "indexFiles" }
  | { op: "searchText"; query: string; options?: ProjectSearchOptions }
  | { op: "gitStatus" }
  | {
      op: "gitCommits";
      limit?: number;
      offset?: number;
      anchor?: string | null;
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
  | { op: "gitReview"; scope?: string; base?: string | null }
  | { op: "gitCommitDiff"; sha: string; parentNumber?: number | null }
  | { op: "gitSwitchBranch"; name: string; create?: boolean }
  | { op: "gitBranchCreate"; name: string; startPoint?: string | null; checkout?: boolean }
  | { op: "gitRemotesList" }
  | { op: "gitPushSafe"; setUpstream?: boolean }
  | { op: "gitFileBlame"; relative: string }
  | { op: "gitWorktreeList" }
  | { op: "gitWorktreeAdd"; path: string; branch: string; createBranch?: boolean }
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
  | { kind: "gitStatus"; data: ProjectGitStatusSnapshot }
  | { kind: "gitCommits"; data: ProjectGitCommitSummary[] }
  | { kind: "gitBranches"; data: ProjectGitBranchesSnapshot }
  | { kind: "diff"; data: { patch: string } }
  | { kind: "gitReview"; data: ProjectGitReview }
  | { kind: "gitMutation"; data: { outcome?: string } }
  | { kind: "gitRemotes"; data: ProjectGitRemoteInfo[] }
  | { kind: "gitBlame"; data: ProjectGitBlameLine[] }
  | { kind: "gitWorktrees"; data: ProjectGitWorktreeItem[] }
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

function expectKind<K extends ProjectResponse["kind"]>(
  response: ProjectResponse,
  kind: K,
): Extract<ProjectResponse, { kind: K }> {
  if (response.kind !== kind) {
    throw new Error(`Unexpected project access response kind: ${response.kind}`);
  }
  return response as Extract<ProjectResponse, { kind: K }>;
}

/** Does one request on the computer that has the project. */
export type ProjectCall = (
  target: ProjectTarget,
  request: ProjectRequest,
) => Promise<ProjectResponse>;

/** Every request about one project, through whatever reaches its computer. */
export function createProjectClient(target: ProjectTarget, call: ProjectCall) {
  return {
    target,
    async listDir(relative = ""): Promise<ProjectDirEntry[]> {
      return expectKind(await call(target, { op: "listDir", relative }), "dirEntries").data;
    },
    async readFile(relative: string): Promise<ProjectFileContent> {
      return expectKind(await call(target, { op: "readFile", relative }), "fileContent").data;
    },
    async writeFile(relative: string, expected: string | null, content: string): Promise<string> {
      return expectKind(
        await call(target, { op: "writeFile", relative, expected, content }),
        "revision",
      ).data.revision;
    },
    async createFile(relative: string, content = ""): Promise<void> {
      expectKind(await call(target, { op: "createFile", relative, content }), "ok");
    },
    /** Saves text that was read at a revision. Sending it twice is fine. */
    async saveFile(relative: string, expectedRevision: string, content: string): Promise<string> {
      return expectKind(
        await call(target, { op: "writeFile", relative, expectedRevision, content }),
        "revision",
      ).data.revision;
    },
    async readBytes(relative: string, offset = 0, length?: number): Promise<ProjectBytes> {
      return expectKind(await call(target, { op: "readBytes", relative, offset, length }), "bytes")
        .data;
    },
    async waitForChange(relative: string, revision: string): Promise<boolean> {
      return expectKind(await call(target, { op: "waitForChange", relative, revision }), "changed")
        .data.changed;
    },
    async waitForRuns(after?: string) {
      const request = { op: "waitForRuns", after } as const;
      return expectKind(await call(target, request), "runSteps").data;
    },
    async runFiles(runId: string, paths: string[], ended: boolean) {
      const request = { op: "runFiles", runId, paths, ended } as const;
      return expectKind(await call(target, request), "runFiles").data;
    },
    async trashEntry(relative: string, expected?: string): Promise<void> {
      expectKind(await call(target, { op: "trashEntry", relative, expected }), "ok");
    },
    async indexFiles(): Promise<ProjectIndexEntry[]> {
      return expectKind(await call(target, { op: "indexFiles" }), "index").data;
    },
    async searchText(query: string, options?: ProjectSearchOptions): Promise<ProjectSearchHit[]> {
      return expectKind(await call(target, { op: "searchText", query, options }), "searchHits")
        .data;
    },
    async gitStatus(): Promise<ProjectGitStatusSnapshot> {
      return expectKind(await call(target, { op: "gitStatus" }), "gitStatus").data;
    },
    async gitCommits(opts?: {
      limit?: number;
      offset?: number;
      anchor?: string | null;
    }): Promise<ProjectGitCommitSummary[]> {
      return expectKind(
        await call(target, {
          op: "gitCommits",
          limit: opts?.limit ?? 100,
          offset: opts?.offset ?? 0,
          anchor: opts?.anchor ?? null,
        }),
        "gitCommits",
      ).data;
    },
    async gitBranches(): Promise<ProjectGitBranchesSnapshot> {
      return expectKind(await call(target, { op: "gitBranches" }), "gitBranches").data;
    },
    async gitStage(paths: string[]): Promise<void> {
      expectKind(await call(target, { op: "gitStage", paths }), "ok");
    },
    async gitUnstage(paths: string[]): Promise<void> {
      expectKind(await call(target, { op: "gitUnstage", paths }), "ok");
    },
    /** Commits with the person's own hooks and signing. Push separately with `gitPushSafe`. */
    async gitCommit(
      message: string,
      opts?: { selection?: "staged" | "all" | null; signed?: boolean },
    ): Promise<string> {
      return expectKind(
        await call(target, {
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
      return expectKind(await call(target, { op: "gitPull" }), "text").data.text;
    },
    /** Throws away one file's unstaged changes, or deletes one untracked file. */
    async gitDiscard(path: string, untracked = false): Promise<string> {
      return expectKind(await call(target, { op: "gitDiscard", path, untracked }), "text").data
        .text;
    },
    async gitReview(scope = "all", base?: string | null): Promise<ProjectGitReview> {
      return expectKind(await call(target, { op: "gitReview", scope, base }), "gitReview").data;
    },
    async gitCommitDiff(sha: string, parentNumber?: number | null): Promise<string> {
      return expectKind(await call(target, { op: "gitCommitDiff", sha, parentNumber }), "diff").data
        .patch;
    },
    async gitSwitchBranch(name: string, create = false): Promise<void> {
      expectKind(await call(target, { op: "gitSwitchBranch", name, create }), "ok");
    },
    async gitBranchCreate(
      name: string,
      startPoint?: string | null,
      checkout = true,
    ): Promise<void> {
      expectKind(await call(target, { op: "gitBranchCreate", name, startPoint, checkout }), "ok");
    },
    async gitRemotesList(): Promise<ProjectGitRemoteInfo[]> {
      return expectKind(await call(target, { op: "gitRemotesList" }), "gitRemotes").data;
    },
    /** Pushes the open branch. Never replaces what the remote has. */
    async gitPushSafe(opts?: { setUpstream?: boolean }): Promise<{ outcome?: string }> {
      return expectKind(
        await call(target, { op: "gitPushSafe", setUpstream: opts?.setUpstream ?? false }),
        "gitMutation",
      ).data;
    },
    async gitFileBlame(relative: string): Promise<ProjectGitBlameLine[]> {
      return expectKind(await call(target, { op: "gitFileBlame", relative }), "gitBlame").data;
    },
    async gitWorktreeList(): Promise<ProjectGitWorktreeItem[]> {
      return expectKind(await call(target, { op: "gitWorktreeList" }), "gitWorktrees").data;
    },
    async gitWorktreeAdd(path: string, branch: string, createBranch = false): Promise<void> {
      expectKind(await call(target, { op: "gitWorktreeAdd", path, branch, createBranch }), "ok");
    },
    async gitConflict(path: string): Promise<GitConflictFile | null> {
      return expectKind(await call(target, { op: "gitConflict", path }), "gitConflict").data;
    },
    /** Answers with the saved file, or nothing once it is resolved. */
    async gitResolveConflict(
      path: string,
      expected: string,
      resolution: GitConflictChange,
    ): Promise<GitConflictFile | null> {
      const request = { op: "gitResolveConflict", path, expected, resolution } as const;
      return expectKind(await call(target, request), "gitConflict").data;
    },
    async gitCommitState(): Promise<GitCommitState> {
      return expectKind(await call(target, { op: "gitCommitState" }), "gitCommitState").data;
    },
    async gitCommitAction(
      expected: GitCommitState,
      change: GitCommitChange,
    ): Promise<ProjectCommitOutcome> {
      const request = { op: "gitCommitAction", expected, change } as const;
      return expectKind(await call(target, request), "gitCommitOutcome").data;
    },
    async changeItems(change: ProjectItemChange): Promise<ProjectItemReceipt> {
      return expectKind(await call(target, { op: "changeItems", change }), "itemsChanged").data;
    },
    /** Items for the `@` of a message. */
    async findFiles(query: string) {
      return expectKind(await call(target, { op: "findFiles", query }), "found").data;
    },
    /** An HTML file with what it uses inside it. */
    async htmlPreview(relative: string): Promise<string> {
      return expectKind(await call(target, { op: "htmlPreview", relative }), "text").data.text;
    },
    /** `from` is a full path on the project's computer, in this or another open project. */
    async copyItem(from: string, to: string) {
      return expectKind(await call(target, { op: "copyItem", from, to }), "copied").data;
    },
    /** The scripts in `misty.json`. They run once the person allowed that version of the file. */
    async repoScripts() {
      return expectKind(await call(target, { op: "repoScripts" }), "repoScripts").data;
    },
    async trustRepoScripts(file: string, sha256: string): Promise<void> {
      const request = { op: "trustRepoScripts", file, sha256 } as const;
      expectKind(await call(target, request), "ok");
    },
    async runRepoScript(script: string): Promise<string> {
      return expectKind(await call(target, { op: "runRepoScript", script }), "text").data.text;
    },
    async setUpWorktree(path: string) {
      return expectKind(await call(target, { op: "setUpWorktree", path }), "worktreeSetUp").data;
    },
    /** A pull request or issue command, with the sign-in the project's computer has. */
    async forge(command: string, args: Record<string, unknown>): Promise<unknown> {
      return expectKind(await call(target, { op: "forge", command, args }), "forge").data;
    },
  };
}

export type ProjectAccessClient = ReturnType<typeof createProjectClient>;
