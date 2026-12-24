// What Git on a project's computer says, in the words of the native side.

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
