import type {
  GithubCommentEdit,
  GitHubPRMergeMethod,
  PRLineDraft,
  PullRequestStack,
  PullRequestThread,
  ReviewReactionAction,
  ReviewThreadAction,
  TrackerPage,
} from "@misty-ui/shared/review";
import type { ForgeIssue, ForgePullRequest, GitPatchDiff } from "./repositoryTypes";

/** A pull request with the repository it is in, at the revision that was looked at. */
export interface PullRequestTarget {
  folder: string;
  account: string;
  remote: string;
  number: number;
  url: string;
  headSha: string;
}
export type ReviewTarget = {
  number: number;
  url: string;
  headSha: string;
  cursor: string | null;
};
export interface ViewedPage {
  viewer: string;
  baseSha: string;
  files: Record<string, boolean>;
  next: string | null;
}
export type TrackerListState = "open" | "closed" | "merged" | "all";
export type GitLabThread = PullRequestThread & { revision: string };

/** Runs one of the project commands on the computer that has the project. */
export type RunForge = <Answer>(command: string, args: Record<string, unknown>) => Promise<Answer>;

/** What a review asks. The desktop asks itself, and the phone asks the computer that has the project. */
export const reviewForge = (run: RunForge) => ({
  pullRequestDiff: (folder: string, number: number) =>
    run<GitPatchDiff>("repo_pr_diff", { folder, number }),
  viewedPage: (folder: string, target: ReviewTarget) =>
    run<ViewedPage>("repo_pr_viewed_page", { folder, target }),
  setViewed: (
    folder: string,
    target: ReviewTarget,
    change: Pick<ViewedPage, "viewer" | "baseSha"> & { path: string; viewed: boolean },
  ) => run<void>("repo_pr_set_viewed", { folder, target, change }),
  lineComment: (
    folder: string,
    target: ReviewTarget,
    comment: Pick<ViewedPage, "viewer" | "baseSha"> & PRLineDraft,
  ) => run<string>("repo_pr_line_comment", { folder, target, comment }),
  gitlabReviewFiles: (target: PullRequestTarget, page: number) =>
    run<{
      revision: string;
      more: boolean;
      files: { path: string; oldPath: string; patch: string; revision: string }[];
    }>("repo_gitlab_review_files", { target, page }),
  gitlabLineComment: (
    target: PullRequestTarget,
    page: number,
    comment: Omit<PRLineDraft, "startLine"> & { revision: string },
  ) => run<{ id: string; threadId: string }>("repo_gitlab_line_comment", { target, page, comment }),
  gitlabDiscussions: (target: PullRequestTarget, page: number) =>
    run<{ threads: GitLabThread[]; next: string | null }>("repo_gitlab_discussions", {
      target,
      page,
    }),
  gitlabDiscussionAction: (
    target: PullRequestTarget,
    page: number,
    change: { id: string; revision: string; action: ReviewThreadAction },
  ) => run<void>("repo_gitlab_discussion_action", { target, page, change }),
  reviewThreads: (folder: string, target: ReviewTarget) =>
    run<{ threads: PullRequestThread[]; next: string | null }>("repo_pr_threads", {
      folder,
      target,
    }),
  reviewThreadAction: (
    folder: string,
    target: ReviewTarget,
    threadId: string,
    action: ReviewThreadAction,
  ) => run<void>("repo_pr_thread_action", { folder, target, threadId, action }),
  editReviewComment: (
    source: PullRequestTarget,
    cursor: string | null,
    threadId: string,
    change: Omit<GithubCommentEdit, "kind">,
  ) =>
    run<void>("repo_pr_edit_comment", {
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
    run<void>("repo_pr_reaction", {
      folder: source.folder,
      account: source.account,
      remote: source.remote,
      target: { number: source.number, url: source.url, headSha: source.headSha, cursor },
      change: { threadId, ...change },
    }),
  readPullRequestStack: (target: PullRequestTarget) =>
    run<PullRequestStack | null>("repo_pr_stack_read", { target }),
  mergePullRequestStack: (
    target: PullRequestTarget,
    expected: PullRequestStack,
    method: GitHubPRMergeMethod,
  ) => run<"merged" | "pending">("repo_pr_stack_merge", { target, expected, method }),
  rebasePullRequestStack: (target: PullRequestTarget, expected: PullRequestStack) =>
    run<"rebased" | "unchanged">("repo_pr_stack_rebase", { target, expected }),
  autoMergePullRequestStack: (
    target: PullRequestTarget,
    expected: PullRequestStack,
    method: GitHubPRMergeMethod | null,
    enable: boolean,
  ) =>
    run<"enabled" | "disabled" | "merged">("repo_pr_stack_auto", {
      target,
      expected,
      method,
      enable,
    }),
  /** A page of a repository's issues or pull requests, with the person who is signed in to it. */
  trackerList: (
    account: string,
    folder: string | null,
    remote: string | null,
    kind: "issues" | "prs",
    filter: TrackerListState,
    cursor?: string,
  ) =>
    run<TrackerPage>("repo_tracker_list", {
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
    filter: TrackerListState,
    { number, url }: { number: number; url: string },
  ) =>
    run<ForgeIssue>("repo_tracker_list", {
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
    filter: TrackerListState,
    { number, url }: { number: number; url: string },
  ) =>
    run<ForgePullRequest>("repo_tracker_list", {
      account,
      folder,
      remote,
      kind: "prs",
      filter,
      item: { number, url },
    }),
});

export type ReviewForge = ReturnType<typeof reviewForge>;
