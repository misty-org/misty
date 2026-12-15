import { invoke } from "@/native/invoke";

export interface GitCommitItem {
  sha: string;
  shortSha: string;
  subject: string;
  author: string;
  dateIso: string;
}

export interface GitDiffFile {
  path: string;
  previousPath?: string | null;
  added: number;
  removed: number;
  patch: string;
}

export interface GitPatchDiff {
  refLabel: string;
  patch: string;
  files: GitDiffFile[];
}

export interface ForgePrCheck {
  name: string;
  status: string;
  url?: string | null;
}

export interface ForgePrReviewComment {
  id: string;
  author: string;
  body: string;
  path?: string | null;
  line?: number | null;
  createdAt?: string | null;
}

export interface ForgePullRequest {
  number: number;
  title: string;
  state: string;
  author: string;
  headRef: string;
  baseRef: string;
  url: string;
  isDraft: boolean;
  reviewDecision?: string | null;
  checks?: ForgePrCheck[];
  reviewComments?: ForgePrReviewComment[];
}

export interface ForgeIssueComment {
  id: string;
  author: string;
  body: string;
  createdAt: string;
}

export interface ForgeIssue {
  number: number;
  title: string;
  state: string;
  author: string;
  url: string;
  labels: string[];
  body?: string;
  createdAt?: string;
  updatedAt?: string;
  assignees?: string[];
  comments?: ForgeIssueComment[];
}

export interface RepoRemoteInfo {
  root: string;
  url: string;
  defaultBranch: string;
}

export const repositoryForgeAPI = {
  diffBase: (folder: string, baseRef?: string) =>
    invoke<GitPatchDiff>("repo_git_diff_base", { folder, baseRef: baseRef ?? null }),
  commitDiff: (folder: string, sha: string) =>
    invoke<GitPatchDiff>("repo_git_commit_diff", { folder, sha }),
  commits: (folder: string, limit = 100) =>
    invoke<GitCommitItem[]>("repo_git_commits", { folder, limit }),
  commitAndPush: (folder: string, message: string, push: boolean) =>
    invoke<string>("repo_git_commit_and_push", { folder, message, push }),
  remoteInfo: (folder: string) => invoke<RepoRemoteInfo>("repo_git_remote_info", { folder }),
  clone: (url: string, parentFolder: string, directoryName?: string) =>
    invoke<string>("repo_git_clone", {
      url,
      parentFolder,
      directoryName: directoryName ?? null,
    }),
  pullRequests: (folder: string) => invoke<ForgePullRequest[]>("repo_pr_list", { folder }),
  mergePullRequest: (folder: string, number: number, autoMerge = false) =>
    invoke<string>("repo_pr_merge", { folder, number, autoMerge }),
  issues: (folder: string, state: "open" | "closed" | "all" = "open") =>
    invoke<ForgeIssue[]>("repo_issue_list", { folder, state }),
  commentIssue: (folder: string, number: number, body: string) =>
    invoke<string>("repo_issue_comment", { folder, number, body }),
  setIssueState: (folder: string, number: number, state: "open" | "closed") =>
    invoke<string>("repo_issue_set_state", { folder, number, state }),
  createIssue: (folder: string, title: string, body: string, labels: string[] = []) =>
    invoke<string>("repo_issue_create", { folder, title, body, labels }),
};
