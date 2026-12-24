import { useCallback, useEffect, useState } from "react";
import { GitSequencerBar, type GitSequencerBarProps } from "@misty/ui";
import { useCheckoutUpdates, useLiveCheckout } from "@/shared/lib/checkout_updates";
import type { ProjectAccessClient, ProjectGitUnfinished } from "./project_access";
import type { GitActions } from "./use_git_actions";

const OPERATIONS: Record<ProjectGitUnfinished, GitSequencerBarProps["operation"]> = {
  merge: "merge",
  rebase: "rebase",
  "cherry-pick": "cherryPick",
  revert: "revert",
};

/** Continue, skip or stop the merge, rebase, cherry-pick or revert Git is waiting on. */
export function GitUnfinishedBar({
  access,
  root,
  git,
}: {
  access: ProjectAccessClient;
  root: string;
  git: GitActions;
}) {
  const [paused, setPaused] = useState<{
    what: ProjectGitUnfinished;
    conflicts: number;
    reason?: string;
  }>();

  const load = useCallback(() => {
    void (async () => {
      const status = await access.gitStatus();
      if (!status.unfinished) return setPaused(undefined);
      const rebase = status.unfinished === "rebase" ? await access.gitRebaseStatus() : undefined;
      setPaused({
        what: status.unfinished,
        conflicts: status.entries.filter((entry) => entry.conflicted).length,
        reason: rebase?.pausedReason ?? undefined,
      });
    })().catch(() => setPaused(undefined));
  }, [access]);
  useEffect(load, [load]);
  useCheckoutUpdates(root, load);
  useLiveCheckout(root, load);

  if (!paused) return null;
  const go = (work: () => ReturnType<ProjectAccessClient["gitContinue"]>) =>
    void git.run(
      async () => {
        const result = await work();
        return { said: result.outcome ?? "Done.", result };
      },
      { changesFiles: true },
    );
  return (
    <GitSequencerBar
      operation={OPERATIONS[paused.what]}
      reason={paused.reason}
      canContinue={!git.busy && paused.conflicts === 0}
      onContinue={() => go(access.gitContinue)}
      onSkip={paused.what === "rebase" ? () => go(access.gitRebaseSkip) : undefined}
      onAbort={() => go(access.gitStop)}
    />
  );
}
