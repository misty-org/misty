import { useEffect, useState } from "react";
import { repositoryForgeAPI, type GitRepoStatus } from "@/features/agents/project_repository";
import { hasTauriInternals } from "@/shared/platform/tauri";
import { parseRemoteFolder } from "@misty/work/project/remote_folder";

/** A checkout on a branch, without conflicts, that has no remote yet. */
export const publishable = (status: GitRepoStatus | undefined): status is GitRepoStatus =>
  status?.hasRemotes === false &&
  !status.upstream &&
  !!status.branch &&
  status.branch !== "HEAD" &&
  status.branch !== "(detached)" &&
  !status.unstaged.some((entry) => entry.status === "U");

/** The branch that could be published from a checkout here. A new `checkout` object reads it again. */
export function usePublishableBranch(checkout: { path: string; git: unknown } | undefined) {
  const [found, setFound] = useState<{ path: string; branch: string }>();
  useEffect(() => {
    if (!checkout?.git || !hasTauriInternals() || parseRemoteFolder(checkout.path)) {
      setFound(undefined);
      return;
    }
    let active = true;
    const { path } = checkout;
    void repositoryForgeAPI.status(path).then(
      (status) => {
        if (active) setFound(publishable(status) ? { path, branch: status.branch } : undefined);
      },
      () => {
        if (active) setFound(undefined);
      },
    );
    return () => {
      active = false;
    };
  }, [checkout]);
  return found && found.path === checkout?.path ? found.branch : undefined;
}
