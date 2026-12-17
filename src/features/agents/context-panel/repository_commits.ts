import { invoke } from "@/native/invoke";

type Target = { account: string; folder: string };
export interface GitCommitState {
  checkoutId: string;
  head: string;
  branch: string | null;
  paused: {
    operation: "cherryPick" | "revert";
    sha: string;
    revision: string;
    canContinue: boolean;
  } | null;
}
export type GitCommitChange =
  | { action: "branch"; sha: string; name: string }
  | { action: "cherryPick" | "revert"; sha: string }
  | { action: "continue" | "abort" };

type Outcome = "applied" | "branchCreated" | "conflict" | "empty" | "aborted";

export const repositoryCommitAPI = {
  state: (target: Target) => invoke<GitCommitState>("repo_git_commit_state", { ...target }),
  apply: (target: Target, expected: GitCommitState, change: GitCommitChange) =>
    invoke<Outcome>("repo_git_commit_action", { ...target, expected, change }),
};
