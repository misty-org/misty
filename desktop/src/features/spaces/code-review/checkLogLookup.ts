import type { CheckLogLookup } from "@misty-ui/desktop";
import { readsCheckLog } from "@misty/work/git/forgeItems";
import { repositoryForgeAPI } from "@/features/agents/projectRepository";
import { pullRequestScope } from "./pullRequestScope";

const open = new Set(["open", "opened"]);

export function checkLogLookup(
  ...args: Parameters<typeof pullRequestScope>
): CheckLogLookup | undefined {
  const [pr] = args;
  if (!pr.checks?.length) return;
  const scope = pullRequestScope(...args);
  if (!scope) return;
  const { owner, gitlab, current, verify, onInvalidate, target: base } = scope;
  const { remote, headSha } = base;
  return (name, checkUrl) => {
    if (
      !readsCheckLog(remote, checkUrl) ||
      pr.checks?.filter((row) => row.name === name && row.url === checkUrl).length !== 1
    )
      return;
    const target = { ...base, name, checkUrl };
    const canRerun = open.has(pr.state.toLowerCase());
    return {
      key: JSON.stringify([owner, target, canRerun]),
      revision: headSha,
      provider: gitlab ? "GitLab" : "GitHub",
      canRerun,
      current,
      onInvalidate,
      async read(jobId) {
        verify();
        const result = await repositoryForgeAPI.checkDetails(target, jobId);
        verify();
        if (jobId !== undefined && result.selected !== jobId)
          throw new Error("The selected job changed.");
        return result;
      },
      async rerun(job, viewer) {
        verify();
        if (!canRerun) throw new Error("Reopen the pull request before retrying.");
        await repositoryForgeAPI.rerunCheck(target, job, viewer);
        verify();
      },
    };
  };
}
