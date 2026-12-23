export interface GitCommitItem {
  sha: string;
  shortSha: string;
  subject: string;
  author: string;
  dateIso: string;
  parentIds?: string[];
  decorations?: string;
  body?: string;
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

export interface GitStatusEntry {
  path: string;
  status: string;
}

export interface GitRepoStatus {
  hasRemotes?: boolean;
  branch: string;
  upstream?: string | null;
  ahead: number;
  behind: number;
  staged: GitStatusEntry[];
  unstaged: GitStatusEntry[];
  untracked: string[];
}

export interface ForgePrCheck {
  providerStatus?: string | null;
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
  ciHeadSha?: string | null;
  headSha?: string | null;
  mergeState?: string | null;
  autoMerge?: boolean;
  baseRef: string;
  url: string;
  isDraft: boolean;
  reviewDecision?: string | null;
  checks?: ForgePrCheck[];
  reviewComments?: ForgePrReviewComment[];
  body?: string;
  createdAt?: string;
  updatedAt?: string;
  additions?: number;
  deletions?: number;
  changedFiles?: number;
  labels?: string[];
  labelColors?: Record<string, string>;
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
  labelColors?: Record<string, string>;
  body?: string;
  createdAt?: string;
  updatedAt?: string;
  assignees?: string[];
  comments?: ForgeIssueComment[];
}

/** Which of a checkout's changes to show. `base` is everything its branch changes. */
export type WorkingDiffScope = "all" | "staged" | "unstaged" | "base";
