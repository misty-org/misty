import { invoke } from "@/native/invoke";

export interface GitCommitItem {
  sha: string;
  shortSha: string;
  subject: string;
  author: string;
  dateIso: string;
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
}

export interface ForgeIssue {
  number: number;
  title: string;
  state: string;
  author: string;
  url: string;
  labels: string[];
}

export interface RepoRemoteInfo {
  root: string;
  url: string;
  defaultBranch: string;
}

export const repositoryForgeAPI = {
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
  issues: (folder: string) => invoke<ForgeIssue[]>("repo_issue_list", { folder }),
};
