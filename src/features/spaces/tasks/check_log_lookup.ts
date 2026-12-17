// Orca checks-tab-request-details and check-job-log execution ownership.
// MIT, Copyright (c) 2026 Lovecast Inc., see NOTICE.
import type { CheckLogLookup } from "@misty/ui";
import { repositoryForgeAPI } from "@/features/agents/project_repository";
import { pullRequestScope } from "./pull_request_scope";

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
    const path = checkUrl.slice(remote.length);
    if (
      !checkUrl.toLowerCase().startsWith(remote.toLowerCase() + "/") ||
      !(
        gitlab ? /^\/-\/pipelines\/[1-9]\d*$/ : /^\/actions\/runs\/[1-9]\d*(?:\/job\/[1-9]\d*)?$/
      ).test(path) ||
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
