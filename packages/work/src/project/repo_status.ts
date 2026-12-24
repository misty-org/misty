import type { GitRepoStatus } from "../git/repository_types";
import type { ProjectAccessClient, ProjectGitStatusSnapshot } from "./project_access";

/** What Git says of a checkout, by where each change stands. */
export function repoStatus(status: ProjectGitStatusSnapshot): GitRepoStatus {
  const { entries } = status;
  return {
    hasRemotes: status.hasRemotes,
    branch: status.branch,
    upstream: status.upstream ?? null,
    ahead: status.ahead,
    behind: status.behind,
    staged: entries
      .filter((entry) => entry.staged)
      .map(({ path, status: xy }) => ({ path, status: xy[0] ?? "M" })),
    unstaged: entries
      .filter((entry) => entry.unstaged || entry.conflicted)
      .map(({ path, status: xy, conflicted }) => ({
        path,
        status: conflicted ? "U" : (xy[1] ?? "M"),
      })),
    untracked: entries.filter((entry) => entry.untracked).map(({ path }) => path),
  };
}

/** Pushes the open branch, and remembers where when it is its first time. */
export async function pushBranch(access: ProjectAccessClient): Promise<string> {
  const { upstream } = await access.gitStatus();
  const { outcome } = await access.gitPushSafe({ setUpstream: !upstream });
  return outcome ?? "";
}
