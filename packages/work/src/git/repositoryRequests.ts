import type {
  BlockChoice,
  CheckJob,
  CheckLogDetails,
  CheckViewer,
  ConflictResolution,
  GitBranchCatalog,
  GitBranchChange,
  GitConflictFile,
  GitHubItemDetails,
  GitHubItemUpdate,
  GitHubPRMergeMethod,
  GithubCommentChange,
  IssueReactionPage,
  ItemField,
  ItemFieldChange,
  ItemFieldPage,
  PullRequestMergeOptions,
  PullRequestThread,
  ReviewerChange,
  ReviewerPage,
  ReviewReactionAction,
  ReviewThreadAction,
} from "@misty-ui/shared/review";
import type { ForgeKind } from "./forgeWords";
import type { IssueTemplates } from "./issueDraft";
import type { IssueStateFilter } from "./issueList";
import type {
  ForgeIssue,
  ForgePullRequest,
  GitCommitItem,
  GitDiffFile,
  GitRepoStatus,
  WorkingDiffScope,
} from "./repositoryTypes";
import type { DraftContext } from "./sourceDrafts";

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
  /** What to ask an agent for, when a draft was wanted. A computer with an older Misty leaves it out. */
  prompt?: string;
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
/** An issue or a pull request on GitHub or GitLab. An issue has no revision to have looked at. */
type OnItem<Args = object> = OnPull<{ url: string; headSha: string | null } & Args>;
type OnRevision<Args = object> = OnPull<{ url: string; headSha: string } & Args>;
type Done = Record<string, never>;
/** GitLab gives a thread a revision, which has to come back with what is done to it. */
export type ReviewThread = PullRequestThread & { revision?: string };

/** What another device can ask about a workspace's repository. */
export interface RepositoryRequests {
  /** `draft` asks how an agent should write a commit, a pull request or a review guide there. */
  "git.changes": {
    args: In<{ scope: WorkingDiffScope; draft?: DraftContext }>;
    answer: CheckoutChanges;
  };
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
  /** `url` finds one that is too old for the list. */
  "pulls.get": {
    args: OnPull<{ filter: PullRequestFilter; url?: string }>;
    answer: ForgePullRequest;
  };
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
  "pulls.reviewers": { args: OnRevision<{ page: number }>; answer: ReviewerPage };
  "pulls.reviewer": { args: OnRevision<{ change: ReviewerChange }>; answer: Done };
  /** What a check's jobs printed. Without `job`, the one that says most. */
  "pulls.check": {
    args: OnRevision<{ name: string; checkUrl: string; job?: number }>;
    answer: CheckLogDetails;
  };
  "pulls.check.rerun": {
    args: OnRevision<{ name: string; checkUrl: string; job: CheckJob; viewer: CheckViewer }>;
    answer: Done;
  };
  /** Descriptions and comments are left out. */
  "issues.list": { args: In<{ filter: IssueStateFilter }>; answer: { issues: ForgeIssue[] } };
  "issues.get": { args: OnPull<{ filter: IssueStateFilter; url?: string }>; answer: ForgeIssue };
  /** Only GitHub has them. */
  "issues.templates": { args: In; answer: { offered?: IssueTemplates } };
  "issues.create": {
    args: In<{
      title: string;
      body: string;
      labels: string[];
      /** What it was started from. GitHub's are checked again before it is made. */
      from?: { revision: string; template: string | null; assignees: string[] };
    }>;
    answer: { metadataApplied: boolean };
  };
  "issues.comment": { args: OnPull<{ body: string }>; answer: Done };
  "issues.comment.change": { args: OnItem<{ change: GithubCommentChange }>; answer: Done };
  /** For a repository somewhere other than GitHub or GitLab, whose issues are only opened and closed. */
  "issues.state": { args: OnPull<{ state: "open" | "closed" }>; answer: Done };
  "issues.reactions": { args: OnItem; answer: IssueReactionPage };
  "issues.react": {
    args: OnItem<{ change: Omit<ReviewReactionAction, "kind"> }>;
    answer: Done;
  };
  /** An issue or a pull request as it is now, or the issue it is a duplicate of. */
  "items.details": { args: OnItem<{ duplicate?: number }>; answer: GitHubItemDetails };
  "items.update": { args: OnItem<{ update: GitHubItemUpdate }>; answer: Done };
  "items.fields": { args: OnItem<{ field: ItemField; page: number }>; answer: ItemFieldPage };
  "items.field": { args: OnItem<{ change: ItemFieldChange }>; answer: Done };
}
