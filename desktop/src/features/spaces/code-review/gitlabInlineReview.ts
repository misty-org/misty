import type { GitPatchDiff } from "@misty/work/git/repositoryTypes";
import { readGitLabReview, readGitLabThreads } from "@misty/work/git/gitlabReview";
import { repositoryForgeAPI } from "@/features/agents/projectRepository";
import type { pullRequestScope } from "./pullRequestScope";

export {
  formatMultilineCommentBody,
  pageNumber,
  type GitLabSnapshot,
} from "@misty/work/git/gitlabReview";

export type GitLabScope = NonNullable<ReturnType<typeof pullRequestScope>>;

export const readGitLab = (scope: GitLabScope, cursor: string | null) =>
  readGitLabThreads(repositoryForgeAPI, scope, cursor);

export const readGitLabFiles = (scope: GitLabScope, diff: GitPatchDiff, active: () => boolean) =>
  readGitLabReview(repositoryForgeAPI, scope, diff, active);
