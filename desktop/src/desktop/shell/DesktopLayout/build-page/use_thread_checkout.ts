import { useEffect, useState } from "react";
import { invoke } from "@/native/invoke";
import { useCheckoutUpdates } from "@/shared/lib/checkout_updates";
import { rememberBuildThreadVisit, type BuildThread } from "./build_threads";
import type { WorktreeInfo } from "./worktrees";
import {
  updateLocalRepository,
  usePlacedFolder,
  useRepositoryRegistry,
} from "./repository_registry";
import { useWatchedCheckout } from "./workspaces/files/watch_checkout";
import { useVerifiedFolder } from "./workspaces/workspace_folder";

/** The folder a thread works in, kept true to what is on the disk. */
export function useThreadCheckout(account: string, scope: string, thread: BuildThread) {
  const repos = useRepositoryRegistry(scope);
  const folderEntry = repos.find((repo) => repo.id === thread.folderId);
  const folderName =
    folderEntry?.name ?? thread.folderPath.split(/[\\/]/).filter(Boolean).pop() ?? "Folder";

  const checkout = usePlacedFolder(scope, thread.checkoutPath);
  const verified = useVerifiedFolder(account, checkout);
  const refreshFolder = verified.refresh;
  useCheckoutUpdates(checkout ?? "", refreshFolder);
  useWatchedCheckout(account, checkout, verified.folder?.path);
  useEffect(() => {
    rememberBuildThreadVisit(scope, thread.id);
  }, [scope, thread.id]);
  useEffect(() => {
    if (!checkout) return;
    window.addEventListener("focus", refreshFolder);
    return () => window.removeEventListener("focus", refreshFolder);
  }, [checkout, refreshFolder]);

  // Git can be set up, or taken away, after the folder was added. The sidebar follows what is there.
  const opened = verified.folder;
  useEffect(() => {
    if (!opened || !folderEntry || opened.path !== folderEntry.path) return;
    if (Boolean(opened.git) !== folderEntry.isGit)
      updateLocalRepository(scope, folderEntry.id, { isGit: Boolean(opened.git) });
  }, [folderEntry, opened, scope]);
  const [existingWorktrees, setExistingWorktrees] = useState<WorktreeInfo[]>([]);

  useEffect(() => {
    if (thread.started || !opened?.git || !account) {
      setExistingWorktrees([]);
      return;
    }
    let active = true;
    void invoke<WorktreeInfo[]>("host_worktree_list", {
      account,
      repo: thread.folderPath,
    })
      .then((list) => {
        if (active) setExistingWorktrees(list);
      })
      .catch(() => {
        if (active) setExistingWorktrees([]);
      });
    return () => {
      active = false;
    };
  }, [account, opened?.git, thread.folderPath, thread.started]);

  return {
    repos,
    folderEntry,
    folderName,
    checkout,
    verified,
    refreshFolder,
    existingWorktrees,
  };
}
