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
  | { op: "gitSwitchBranch"; name: string; create?: boolean };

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
  | { kind: "diff"; data: { patch: string } };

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
    async gitSwitchBranch(name: string, create = false): Promise<void> {
      expectKind(await callProjectAccess(target, { op: "gitSwitchBranch", name, create }), "ok");
    },
  };
}
