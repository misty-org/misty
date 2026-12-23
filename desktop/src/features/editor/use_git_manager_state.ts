import { useCallback, useEffect, useState } from "react";
import { notify } from "@misty/ui";
import { checkoutChanged } from "@/shared/lib/checkout_updates";
import type { PendingPreviewAction } from "./GitBranchesSection";
import type {
  ProjectAccessClient,
  ProjectGitBisectStatus,
  ProjectGitBranchesSnapshot,
  ProjectGitLfsStatus,
  ProjectGitLostCommit,
  ProjectGitMutationResult,
  ProjectGitRebaseStatus,
  ProjectGitRecoveryPoint,
  ProjectGitRemoteInfo,
  ProjectGitStashEntry,
  ProjectGitSubmoduleItem,
  ProjectGitTagInfo,
  ProjectGitWorktreeItem,
} from "./project_access";

/** Loads Git manager state and executes previewed mutations with pinned recovery Undo toasts. */
export function useGitManagerState({
  open,
  access,
  root,
}: {
  open: boolean;
  access: ProjectAccessClient;
  root: string;
}) {
  const [loading, setLoading] = useState(false);
  const [busy, setBusy] = useState(false);
  const [branches, setBranches] = useState<ProjectGitBranchesSnapshot | null>(null);
  const [stashes, setStashes] = useState<ProjectGitStashEntry[]>([]);
  const [tags, setTags] = useState<ProjectGitTagInfo[]>([]);
  const [remotes, setRemotes] = useState<ProjectGitRemoteInfo[]>([]);
  const [points, setPoints] = useState<ProjectGitRecoveryPoint[]>([]);
  const [rebaseStatus, setRebaseStatus] = useState<ProjectGitRebaseStatus | null>(null);
  const [bisect, setBisect] = useState<ProjectGitBisectStatus | null>(null);
  const [worktrees, setWorktrees] = useState<ProjectGitWorktreeItem[]>([]);
  const [submodules, setSubmodules] = useState<ProjectGitSubmoduleItem[]>([]);
  const [lfs, setLfs] = useState<ProjectGitLfsStatus | null>(null);
  const [lostCommits, setLostCommits] = useState<ProjectGitLostCommit[]>([]);
  const [pendingAction, setPendingAction] = useState<PendingPreviewAction | null>(null);

  const loadAll = useCallback(async () => {
    setLoading(true);
    try {
      const [br, st, tg, rm, pt, rb, bs, wt, sm, lf, lc] = await Promise.all([
        access.gitBranches(),
        access.gitStashList(),
        access.gitTagsList(),
        access.gitRemotesList(),
        access.gitRecoveryList(),
        access.gitRebaseStatus().catch(() => null),
        access.gitBisectStatus().catch(() => null),
        access.gitWorktreeList().catch(() => []),
        access.gitSubmodulesList().catch(() => []),
        access.gitLfsStatus().catch(() => null),
        access.gitLostCommits(60).catch(() => []),
      ]);
      setBranches(br);
      setStashes(st);
      setTags(tg);
      setRemotes(rm);
      setPoints(pt);
      setRebaseStatus(rb);
      setBisect(bs);
      setWorktrees(wt);
      setSubmodules(sm);
      setLfs(lf);
      setLostCommits(lc);
    } catch (err) {
      notify({ tone: "error", message: err instanceof Error ? err.message : String(err) });
    } finally {
      setLoading(false);
    }
  }, [access]);

  useEffect(() => {
    if (open) void loadAll();
  }, [loadAll, open]);

  const undoPoint = useCallback(
    async (point: ProjectGitRecoveryPoint) => {
      setBusy(true);
      try {
        await access.gitRecoveryUndo(point.id);
        checkoutChanged(root);
        await loadAll();
        notify({ message: `Undid “${point.action}”.` });
      } catch (err) {
        notify({ tone: "error", message: err instanceof Error ? err.message : String(err) });
      } finally {
        setBusy(false);
      }
    },
    [access, loadAll, root],
  );

  const announceMutation = useCallback(
    (message: string, result?: ProjectGitMutationResult) => {
      const point = result?.recoveryPoint;
      notify({
        message,
        action: point ? { label: "Undo", onSelect: () => void undoPoint(point) } : undefined,
      });
    },
    [undoPoint],
  );

  const runAction = useCallback(
    async (work: () => Promise<void>) => {
      setBusy(true);
      try {
        await work();
        checkoutChanged(root);
        await loadAll();
      } catch (err) {
        notify({ tone: "error", message: err instanceof Error ? err.message : String(err) });
      } finally {
        setBusy(false);
      }
    },
    [loadAll, root],
  );

  const openPreview = useCallback(
    (req: PendingPreviewAction) => {
      const wrapped: PendingPreviewAction = {
        ...req,
        execute: async () => {
          const p = req.preview;
          if (p.kind === "merge") {
            const res = await access.gitMerge(p.source, { squash: p.squash });
            announceMutation(
              res.outcome === "conflicts"
                ? `Merge paused with conflicts in ${res.conflictedFiles.length} file${res.conflictedFiles.length === 1 ? "" : "s"}.`
                : `Merged ${p.source}.`,
              res,
            );
          } else if (p.kind === "deleteBranch") {
            const res = await access.gitBranchDelete(p.name, p.force);
            announceMutation(`Deleted branch ${p.name}.`, res);
          } else if (p.kind === "renameBranch") {
            const res = await access.gitBranchRename(p.oldName, p.newName);
            announceMutation(`Renamed ${p.oldName} to ${p.newName}.`, res);
          } else if (p.kind === "deleteTag") {
            const res = await access.gitTagDelete(p.name);
            announceMutation(`Deleted tag ${p.name}.`, res);
          } else if (p.kind === "dropStash") {
            const res = await access.gitStashDrop(p.index);
            announceMutation(`Dropped stash@{${p.index}}.`, res);
          } else if (p.kind === "forcePush") {
            const res = await access.gitPushSafe({
              remote: p.remote,
              branch: p.branch,
              forceWithLease: true,
            });
            announceMutation("Safe force push completed.", res);
          } else if (p.kind === "reset") {
            const mode = (p.mode === "soft" || p.mode === "hard" ? p.mode : "mixed") as
              | "soft"
              | "mixed"
              | "hard";
            const res = await access.gitReset(p.target, mode);
            announceMutation(res.outcome ?? `Reset (${mode}) to ${p.target}.`, res);
          } else if (p.kind === "rebase") {
            const res = await access.gitRebaseStart(p.onto, []);
            announceMutation(res.outcome ?? `Rebased onto ${p.onto}.`, res);
          } else {
            await req.execute();
          }
        },
      };
      setPendingAction(wrapped);
    },
    [access, announceMutation],
  );

  return {
    loading,
    busy,
    branches,
    stashes,
    tags,
    remotes,
    points,
    rebaseStatus,
    bisect,
    worktrees,
    submodules,
    lfs,
    lostCommits,
    pendingAction,
    setPendingAction,
    loadAll,
    undoPoint,
    announceMutation,
    runAction,
    openPreview,
  };
}
