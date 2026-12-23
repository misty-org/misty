import { useCallback, useEffect, useRef, useState } from "react";
import { notify } from "@misty/ui";
import { useCheckoutUpdates } from "@/shared/lib/checkout_updates";
import type {
  ProjectAccessClient,
  ProjectGitBisectStatus,
  ProjectGitBranchesSnapshot,
  ProjectGitLfsStatus,
  ProjectGitLostCommit,
  ProjectGitRecoveryPoint,
  ProjectGitRemoteInfo,
  ProjectGitStashEntry,
  ProjectGitSubmoduleItem,
  ProjectGitTagInfo,
  ProjectGitWorktreeItem,
} from "./project_access";

interface GitManagerState {
  branches: ProjectGitBranchesSnapshot;
  stashes: ProjectGitStashEntry[];
  tags: ProjectGitTagInfo[];
  remotes: ProjectGitRemoteInfo[];
  points: ProjectGitRecoveryPoint[];
  bisect: ProjectGitBisectStatus | null;
  worktrees: ProjectGitWorktreeItem[];
  submodules: ProjectGitSubmoduleItem[];
  lfs: ProjectGitLfsStatus | null;
}

/** Reads everything Git tools show, and again whenever the checkout changes. */
export function useGitManagerState({
  open,
  lost,
  access,
  root,
}: {
  open: boolean;
  /** Lost commits are on screen. Finding them reads the whole repository, so it waits for this. */
  lost: boolean;
  access: ProjectAccessClient;
  root: string;
}) {
  const [state, setState] = useState<GitManagerState>();
  const [lostCommits, setLostCommits] = useState<ProjectGitLostCommit[]>();
  const latest = useRef(0);

  const load = useCallback(async () => {
    const mine = ++latest.current;
    try {
      const [branches, stashes, tags, remotes, points, bisect, worktrees, submodules, lfs] =
        await Promise.all([
          access.gitBranches(),
          access.gitStashList(),
          access.gitTagsList(),
          access.gitRemotesList(),
          access.gitRecoveryList(),
          access.gitBisectStatus().catch(() => null),
          access.gitWorktreeList().catch(() => []),
          access.gitSubmodulesList().catch(() => []),
          access.gitLfsStatus().catch(() => null),
        ]);
      if (mine !== latest.current) return;
      setState({ branches, stashes, tags, remotes, points, bisect, worktrees, submodules, lfs });
    } catch (err) {
      if (mine !== latest.current) return;
      notify({ tone: "error", message: err instanceof Error ? err.message : String(err) });
    }
  }, [access]);

  useEffect(() => {
    if (open) void load();
  }, [load, open]);
  useCheckoutUpdates(
    root,
    useCallback(() => {
      if (open) void load();
    }, [load, open]),
  );

  useEffect(() => {
    if (!open || !lost) return;
    let cancelled = false;
    setLostCommits(undefined);
    void access
      .gitLostCommits(60)
      .catch((err: unknown) => {
        if (!cancelled) {
          notify({ tone: "error", message: err instanceof Error ? err.message : String(err) });
        }
        return [];
      })
      .then((commits) => {
        if (!cancelled) setLostCommits(commits);
      });
    return () => {
      cancelled = true;
    };
  }, [access, lost, open]);

  return { state, lostCommits };
}
