import type {
  BlockChoice,
  ConflictResolution,
  GitBranchCatalog,
  GitBranchChange,
  GitConflictFile,
  GitHubPRMergeMethod,
  PullRequestMergeOptions,
  PullRequestThread,
  ReviewThreadAction,
} from "@misty/ui/review";
import type { ForgeKind } from "./forge_words";
import type {
  ForgePullRequest,
  GitCommitItem,
  GitDiffFile,
  GitRepoStatus,
  WorkingDiffScope,
} from "./repository_types";

/** A changed file with its line counts. Its lines are asked for one file at a time. */
export type ChangedPath = Omit<GitDiffFile, "patch">;

/** A workspace's checkout as another device shows it. Where it is on the computer stays there. */
export interface CheckoutChanges {
  status: GitRepoStatus;
  /** What the branch is compared with, such as "main". */
  base: string;
  files: ChangedPath[];
  /** Given when a file is staged and changed again since. Otherwise both sides have the counts of `files`. */
  staged?: ChangedPath[];
  unstaged?: ChangedPath[];
  /** Where the repository is kept. Without it there are no pull requests. */
  forge?: ForgeKind;
}

/** Where a diff comes from. */
export type DiffSource =
  | { kind: "working"; scope: WorkingDiffScope }
  | { kind: "commit"; sha: string }
  | { kind: "pull"; number: number };

export type PullRequestFilter = "open" | "closed" | "merged" | "all";
export type PullRequestChange = "close" | "reopen" | "draft" | "ready" | "disable-auto";
export type PullRequestReview = "approve" | "request-changes" | "comment";

type In<Args = object> = { workspace: string } & Args;
type OnPull<Args = object> = In<{ number: number } & Args>;
/** The revision that was reviewed. The computer refuses when the pull request has changed since. */
type Reviewed = { url: string; headSha: string; cursor: string | null };
type Done = Record<string, never>;
/** GitLab gives a thread a revision, which has to come back with what is done to it. */
export type ReviewThread = PullRequestThread & { revision?: string };

/** What another device can ask about a workspace's repository. */
export interface RepositoryRequests {
  "git.changes": { args: In<{ scope: WorkingDiffScope }>; answer: CheckoutChanges };
  /** Every file of a diff with its line counts, or the lines of the one at `path`. */
  "git.diff": {
    args: In<{ source: DiffSource; path?: string }>;
    answer: { files: (ChangedPath & { patch?: string; tooLarge?: boolean })[] };
  };
  "git.commits": {
    args: In<{ limit: number; anchor?: string; offset?: number }>;
    answer: { commits: GitCommitItem[] };
  };
  /** Without paths, every change. */
  "git.stage": { args: In<{ paths: string[]; undo?: boolean }>; answer: Done };
  "git.discard": { args: In<{ path: string; untracked: boolean }>; answer: Done };
  "git.commit": {
    args: In<{ message: string; push: boolean; selection: "all" | "staged" }>;
    /** Why the push failed after the commit was made. */
    answer: { pushError?: string };
  };
  "git.push": { args: In; answer: Done };
  "git.pull": { args: In; answer: Done };
  "git.conflict": { args: In<{ path: string }>; answer: GitConflictFile };
  /** `choices` settles each of the file's conflicts in turn. Without them it is resolved as it stands. */
  "git.conflict.resolve": {
    args: In<{
      path: string;
      revision: string;
      resolution: ConflictResolution;
      choices?: BlockChoice[];
    }>;
    answer: Done;
  };
  "git.branches": { args: In; answer: GitBranchCatalog };
  /** Refused when the checkout or the branch changed since it was listed. */
  "git.switch": { args: In<{ change: GitBranchChange }>; answer: Done };
  /** Descriptions and comments are left out. */
  "pulls.list": { args: In<{ filter: PullRequestFilter }>; answer: { pulls: ForgePullRequest[] } };
  "pulls.get": { args: OnPull<{ filter: PullRequestFilter }>; answer: ForgePullRequest };
  "pulls.create": {
    args: In<{ title: string; body: string; base?: string; draft: boolean }>;
    answer: Done;
  };
  "pulls.comment": { args: OnPull<{ body: string }>; answer: Done };
  "pulls.review": { args: OnPull<{ event: PullRequestReview; body: string }>; answer: Done };
  "pulls.change": { args: OnPull<{ change: PullRequestChange }>; answer: Done };
  "pulls.merge.options": { args: In; answer: PullRequestMergeOptions };
  "pulls.merge": {
    args: OnPull<{ method?: GitHubPRMergeMethod; auto: boolean; headSha?: string | null }>;
    answer: Done;
  };
  "pulls.checkout": { args: OnPull; answer: Done };
  "pulls.threads": {
    args: OnPull<Reviewed>;
    answer: { threads: ReviewThread[]; next: string | null };
  };
  "pulls.thread": {
    args: OnPull<Reviewed & { thread: string; revision?: string; action: ReviewThreadAction }>;
    answer: Done;
  };
}
