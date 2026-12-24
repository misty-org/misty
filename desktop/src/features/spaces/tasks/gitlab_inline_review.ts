import type { GitPatchDiff } from "@misty/work/git/repository_types";
import { readGitLabReview, readGitLabThreads } from "@misty/work/git/gitlab_review";
import { repositoryForgeAPI } from "@/features/agents/project_repository";
import type { pullRequestScope } from "./pull_request_scope";

export {
  formatMultilineCommentBody,
  pageNumber,
  type GitLabSnapshot,
} from "@misty/work/git/gitlab_review";

export type GitLabScope = NonNullable<ReturnType<typeof pullRequestScope>>;

export const readGitLab = (scope: GitLabScope, cursor: string | null) =>
  readGitLabThreads(repositoryForgeAPI, scope, cursor);

export const readGitLabFiles = (scope: GitLabScope, diff: GitPatchDiff, active: () => boolean) =>
  readGitLabReview(repositoryForgeAPI, scope, diff, active);
