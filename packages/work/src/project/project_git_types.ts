// What Git on a project's computer says, in the words of the native side.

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

export interface ProjectGitRemoteInfo {
  name: string;
  fetchUrl: string;
  pushUrl: string;
}

export interface ProjectGitBlameLine {
  line: number;
  sha: string;
  shortSha: string;
  author: string;
  authorTime: number;
  summary: string;
}

export interface ProjectGitWorktreeItem {
  path: string;
  head: string;
  branch: string | null;
  bare: boolean;
  detached: boolean;
  main: boolean;
}

/** Everything a review shows of a checkout, with its new files. */
export interface ProjectGitReview {
  /** What the changes are compared with. */
  label: string;
  /** The branch this repository's work goes into. */
  base: string;
  patch: string;
}
