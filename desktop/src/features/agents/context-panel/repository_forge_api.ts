import type {
  GithubProjectPage,
  GithubProjectDirectory,
  GithubProjectChange,
  ReviewerPage,
  PullRequestStack,
  StackMergeMethod,
  ItemField,
  ItemFieldPage,
  ItemFieldChange,
  GitHubItemDetails,
  GitHubItemUpdate,
  ReviewerChange,
  CheckJob,
  CheckViewer,
  CheckLogDetails,
  TrackerPage,
  TrackerState,
  GitBranchCatalog,
  GitBranchChange,
  PRLineDraft,
  PullRequestThread,
  ReviewThreadAction,
  ReviewReactionAction,
  GithubCommentEdit,
  GithubCommentChange,
  IssueReactionPage,
} from "@misty/ui";
import { invoke } from "@/native/invoke";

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

interface PullRequestTarget {
  folder: string;
  account: string;
  remote: string;
  number: number;
  url: string;
  headSha: string;
}
interface CheckTarget extends PullRequestTarget {
  name: string;
  checkUrl: string;
}
type ItemTarget = Omit<PullRequestTarget, "headSha"> & { headSha: string | null };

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

export interface RepoRemoteInfo {
  root: string;
  url: string;
  defaultBranch: string;
}

export type WorkingDiffScope = "all" | "staged" | "unstaged" | "base";

type ReviewTarget = { number: number; url: string; headSha: string; cursor: string | null };
export interface ViewedPage {
  viewer: string;
  baseSha: string;
  files: Record<string, boolean>;
  next: string | null;
}
interface GithubProjectRequest {
  account: string;
  remote: string;
  url: string;
  cursor: string | null;
  expected?: string;
}

export const repositoryForgeAPI = {
  discoverGithubProjects: (account: string, remote: string) =>
    invoke<GithubProjectDirectory>("repo_github_discover_projects", { account, remote }),
  githubProject: (request: GithubProjectRequest) =>
    invoke<GithubProjectPage>("repo_github_project", { request }),
  changeGithubProjectField: (request: GithubProjectRequest, change: GithubProjectChange) =>
    invoke<void>("repo_github_change_project_field", { request, change }),
  trackerList: (
    account: string,
    folder: string | null,
    remote: string | null,
    kind: "issues" | "prs",
    filter: TrackerState,
    cursor?: string,
  ) =>
    invoke<TrackerPage>("repo_tracker_list", {
      account,
      folder,
      remote,
      kind,
      filter,
      ...(cursor && { cursor }),
    }),
  trackerIssue: (
    account: string,
    folder: string,
    remote: string,
    filter: TrackerState,
    { number, url }: { number: number; url: string },
  ) =>
    invoke<ForgeIssue>("repo_tracker_list", {
      account,
      folder,
      remote,
      kind: "issues",
      filter,
      item: { number, url },
    }),
  trackerPullRequest: (
    account: string,
    folder: string,
    remote: string,
    filter: TrackerState,
    { number, url }: { number: number; url: string },
  ) =>
    invoke<ForgePullRequest>("repo_tracker_list", {
      account,
      folder,
      remote,
      kind: "prs",
      filter,
      item: { number, url },
    }),
  trackerDetails: (target: ItemTarget, duplicate?: number) =>
    invoke<GitHubItemDetails>("repo_tracker_details", { target, duplicate: duplicate ?? null }),
  updateTrackerDetails: (target: ItemTarget, update: GitHubItemUpdate) =>
    invoke<void>("repo_tracker_update_details", { target, update }),
  changeIssueComment: (target: ItemTarget, change: GithubCommentChange) =>
    invoke<void>("repo_issue_change_comment", {
      target,
      change: {
        action: change.kind,
        commentId: change.commentId,
        revision: change.revision,
        body: change.kind === "edit" ? change.body : null,
      },
    }),
  issueReactions: (target: ItemTarget) =>
    invoke<IssueReactionPage>("repo_issue_reactions", { target }),
  reactToIssue: (target: ItemTarget, change: Omit<ReviewReactionAction, "kind">) =>
    invoke<void>("repo_issue_react", { target, change }),
  trackerFields: (target: ItemTarget, field: ItemField, page: number) =>
    invoke<ItemFieldPage>("repo_tracker_fields", { target, field, page }),
  changeTrackerField: (target: ItemTarget, change: ItemFieldChange) =>
    invoke<void>("repo_tracker_change_field", { target, change }),
  reviewers: (target: PullRequestTarget, page: number) =>
    invoke<ReviewerPage>("repo_pr_reviewers", { target, page }),
  changeReviewer: (
    target: PullRequestTarget,
    { action, viewer, expected, page, person }: ReviewerChange,
  ) => invoke<void>("repo_pr_change_reviewer", { target, page, viewer, expected, person, action }),
  checkDetails: (target: CheckTarget, jobId?: number) =>
    invoke<CheckLogDetails>("repo_pr_check_details", { target, jobId: jobId ?? null }),
  rerunCheck: (target: CheckTarget, job: CheckJob, viewer: CheckViewer) =>
    invoke<void>("repo_pr_rerun_check", { target, job, viewer }),
  viewedPage: (folder: string, target: ReviewTarget) =>
    invoke<ViewedPage>("repo_pr_viewed_page", { folder, target }),
  setViewed: (
    folder: string,
    target: ReviewTarget,
    change: Pick<ViewedPage, "viewer" | "baseSha"> & { path: string; viewed: boolean },
  ) => invoke<void>("repo_pr_set_viewed", { folder, target, change }),
  lineComment: (
    folder: string,
    target: ReviewTarget,
    comment: Pick<ViewedPage, "viewer" | "baseSha"> & PRLineDraft,
  ) => invoke<string>("repo_pr_line_comment", { folder, target, comment }),
  gitlabReviewFiles: (target: PullRequestTarget, page: number) =>
    invoke<{
      revision: string;
      more: boolean;
      files: { path: string; oldPath: string; patch: string; revision: string }[];
    }>("repo_gitlab_review_files", { target, page }),
  gitlabLineComment: (
    target: PullRequestTarget,
    page: number,
    comment: Omit<PRLineDraft, "startLine"> & { revision: string },
  ) =>
    invoke<{ id: string; threadId: string }>("repo_gitlab_line_comment", { target, page, comment }),
  gitlabDiscussions: (target: PullRequestTarget, page: number) =>
    invoke<{ threads: (PullRequestThread & { revision: string })[]; next: string | null }>(
      "repo_gitlab_discussions",
      { target, page },
    ),
  gitlabDiscussionAction: (
    target: PullRequestTarget,
    page: number,
    change: { id: string; revision: string; action: ReviewThreadAction },
  ) => invoke<void>("repo_gitlab_discussion_action", { target, page, change }),
  reviewThreads: (folder: string, target: ReviewTarget) =>
    invoke<{ threads: PullRequestThread[]; next: string | null }>("repo_pr_threads", {
      folder,
      target,
    }),
  editReviewComment: (
    source: PullRequestTarget,
    cursor: string | null,
    threadId: string,
    change: Omit<GithubCommentEdit, "kind">,
  ) =>
    invoke<void>("repo_pr_edit_comment", {
      folder: source.folder,
      account: source.account,
      remote: source.remote,
      target: { number: source.number, url: source.url, headSha: source.headSha, cursor },
      change: { threadId, ...change },
    }),
  reviewReaction: (
    source: PullRequestTarget,
    cursor: string | null,
    threadId: string,
    change: Omit<ReviewReactionAction, "kind">,
  ) =>
    invoke<void>("repo_pr_reaction", {
      folder: source.folder,
      account: source.account,
      remote: source.remote,
      target: { number: source.number, url: source.url, headSha: source.headSha, cursor },
      change: { threadId, ...change },
    }),
  reviewThreadAction: (
    folder: string,
    target: ReviewTarget,
    threadId: string,
    action: ReviewThreadAction,
  ) => invoke<void>("repo_pr_thread_action", { folder, target, threadId, action }),
  branches: (folder: string, account: string) =>
    invoke<GitBranchCatalog>("repo_git_branches", { folder, account }),
  switchBranch: (folder: string, account: string, change: GitBranchChange) =>
    invoke<void>("repo_git_switch_branch", { folder, account, change }),
  status: (folder: string) => invoke<GitRepoStatus>("repo_git_status", { folder }),
  workingDiff: (folder: string, scope: WorkingDiffScope, baseRef?: string) =>
    invoke<GitPatchDiff>("repo_git_working_diff", {
      folder,
      scope,
      baseRef: baseRef ?? null,
    }),
  stage: (folder: string, paths: string[] = []) =>
    invoke<string>("repo_git_stage", { folder, paths }),
  unstage: (folder: string, paths: string[] = []) =>
    invoke<string>("repo_git_unstage", { folder, paths }),
  discard: (folder: string, path: string, untracked: boolean) =>
    invoke<string>("repo_git_discard", { folder, path, untracked }),
  push: (folder: string) => invoke<string>("repo_git_push", { folder }),
  pull: (folder: string) => invoke<string>("repo_git_pull", { folder }),
  diffBase: (folder: string, baseRef?: string) =>
    invoke<GitPatchDiff>("repo_git_diff_base", { folder, baseRef: baseRef ?? null }),
  commitDiff: (folder: string, sha: string, parentNumber?: number) =>
    invoke<GitPatchDiff>("repo_git_commit_diff", { folder, sha, parentNumber }),
  commits: (folder: string, limit = 100, anchor?: string, offset?: number) =>
    invoke<GitCommitItem[]>("repo_git_commits", { folder, limit, anchor, offset }),
  commitAndPush: (
    folder: string,
    message: string,
    push: boolean,
    selection?: "all" | "staged",
    signed?: boolean,
  ) =>
    invoke<string>("repo_git_commit_and_push", {
      folder,
      message,
      push,
      selection,
      ...(signed !== undefined ? { signed } : {}),
    }),
  remoteInfo: (folder: string) => invoke<RepoRemoteInfo>("repo_git_remote_info", { folder }),
  clone: (url: string, parentFolder: string, directoryName?: string) =>
    invoke<string>("repo_git_clone", {
      url,
      parentFolder,
      directoryName: directoryName ?? null,
    }),
  pullRequests: (folder: string, state: "open" | "closed" | "merged" | "all" = "open") =>
    invoke<ForgePullRequest[]>("repo_pr_list", { folder, state }),
  pullRequestDiff: (folder: string, number: number) =>
    invoke<GitPatchDiff>("repo_pr_diff", { folder, number }),
  commentPullRequest: (folder: string, number: number, body: string) =>
    invoke<string>("repo_pr_comment", { folder, number, body }),
  reviewPullRequest: (
    folder: string,
    number: number,
    event: "approve" | "request-changes" | "comment",
    body: string,
  ) => invoke<string>("repo_pr_review", { folder, number, event, body }),
  checkoutPullRequest: (folder: string, number: number) =>
    invoke<string>("repo_pr_checkout", { folder, number }),
  createPullRequest: (folder: string, title: string, body: string, base?: string, draft = false) =>
    invoke<string>("repo_pr_create", {
      folder,
      title,
      body,
      base: base ?? null,
      draft,
    }),
  readPullRequestStack: (target: PullRequestTarget) =>
    invoke<PullRequestStack | null>("repo_pr_stack_read", { target }),
  mergePullRequestStack: (
    target: PullRequestTarget,
    expected: PullRequestStack,
    method: StackMergeMethod,
  ) => invoke<"merged" | "pending">("repo_pr_stack_merge", { target, expected, method }),
  rebasePullRequestStack: (target: PullRequestTarget, expected: PullRequestStack) =>
    invoke<"rebased" | "unchanged">("repo_pr_stack_rebase", { target, expected }),
  autoMergePullRequestStack: (
    target: PullRequestTarget,
    expected: PullRequestStack,
    method: StackMergeMethod | null,
    enable: boolean,
  ) =>
    invoke<"enabled" | "disabled" | "merged">("repo_pr_stack_auto", {
      target,
      expected,
      method,
      enable,
    }),
  mergeOptions: (folder: string) =>
    invoke<{
      viewerDefaultMergeMethod?: string | null;
      mergeCommitAllowed: boolean;
      squashMergeAllowed: boolean;
      rebaseMergeAllowed: boolean;
      viewerPermission?: string | null;
    }>("repo_pr_merge_options", { folder }),
  transitionPullRequest: (
    folder: string,
    number: number,
    action: "close" | "reopen" | "draft" | "ready" | "disable-auto",
  ) => invoke<string>("repo_pr_transition", { folder, number, action }),
  mergePullRequest: (
    folder: string,
    number: number,
    autoMerge = false,
    method?: "squash" | "merge" | "rebase",
    expectedHeadSha?: string | null,
    target?: PullRequestTarget,
  ) =>
    invoke<string>("repo_pr_merge", {
      folder,
      number,
      autoMerge,
      method,
      expectedHeadSha,
      ...(target && { target }),
    }),
  issues: (folder: string, state: "open" | "closed" | "all" = "open") =>
    invoke<ForgeIssue[]>("repo_issue_list", { folder, state }),
  commentIssue: (folder: string, number: number, body: string) =>
    invoke<string>("repo_issue_comment", { folder, number, body }),
  setIssueState: (folder: string, number: number, state: "open" | "closed") =>
    invoke<string>("repo_issue_set_state", { folder, number, state }),
  createIssue: (folder: string, title: string, body: string, labels: string[] = []) =>
    invoke<string>("repo_issue_create", { folder, title, body, labels }),
};
