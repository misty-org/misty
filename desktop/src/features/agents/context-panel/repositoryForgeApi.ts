import type {
  GithubProjectPage,
  GithubProjectDirectory,
  GithubProjectChange,
  ReviewerPage,
  ItemField,
  ItemFieldPage,
  ItemFieldChange,
  GitHubItemDetails,
  GitHubItemUpdate,
  ReviewerChange,
  CheckJob,
  CheckViewer,
  CheckLogDetails,
  GitBranchCatalog,
  GitBranchChange,
  ReviewReactionAction,
  GithubCommentChange,
  IssueReactionPage,
} from "@misty-ui/desktop";
import type {
  ForgeIssue,
  ForgePullRequest,
  GitCommitItem,
  GitPatchDiff,
  GitRepoStatus,
  WorkingDiffScope,
} from "@misty/core/git/repositoryTypes";
import { reviewForge, type PullRequestTarget } from "@misty/core/git/reviewForge";
import { invoke } from "@api/native/invoke";

export type * from "@misty/core/git/repositoryTypes";

interface CheckTarget extends PullRequestTarget {
  name: string;
  checkUrl: string;
}
type ItemTarget = Omit<PullRequestTarget, "headSha"> & { headSha: string | null };

export interface RepoRemoteInfo {
  root: string;
  url: string;
  defaultBranch: string;
}

export interface GitSubmoduleInfo {
  path: string;
  absPath: string;
  commit: string;
  describe?: string | null;
  status: "clean" | "modified" | "uninitialized" | "conflict";
}

interface GithubProjectRequest {
  account: string;
  remote: string;
  url: string;
  cursor: string | null;
  expected?: string;
}

export const repositoryForgeAPI = {
  ...reviewForge((command, args) => invoke(command, args)),
  discoverGithubProjects: (account: string, remote: string) =>
    invoke<GithubProjectDirectory>("repo_github_discover_projects", { account, remote }),
  githubProject: (request: GithubProjectRequest) =>
    invoke<GithubProjectPage>("repo_github_project", { request }),
  changeGithubProjectField: (request: GithubProjectRequest, change: GithubProjectChange) =>
    invoke<void>("repo_github_change_project_field", { request, change }),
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
  branches: (folder: string, account: string) =>
    invoke<GitBranchCatalog>("repo_git_branches", { folder, account }),
  switchBranch: (folder: string, account: string, change: GitBranchChange) =>
    invoke<void>("repo_git_switch_branch", { folder, account, change }),
  status: (folder: string) => invoke<GitRepoStatus>("repo_git_status", { folder }),
  submodules: (folder: string) => invoke<GitSubmoduleInfo[]>("repo_git_submodules", { folder }),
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
