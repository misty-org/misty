import type { GitCommitChange, GitCommitState } from "@misty/work/git/repository_types";
import { invoke } from "@/native/invoke";

export type { GitCommitChange, GitCommitState };

type Target = { account: string; folder: string };
type Outcome = "applied" | "branchCreated" | "conflict" | "empty" | "aborted";

export const repositoryCommitAPI = {
  state: (target: Target) => invoke<GitCommitState>("repo_git_commit_state", { ...target }),
  apply: (target: Target, expected: GitCommitState, change: GitCommitChange) =>
    invoke<Outcome>("repo_git_commit_action", { ...target, expected, change }),
};
