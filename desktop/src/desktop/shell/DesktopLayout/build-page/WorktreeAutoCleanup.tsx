import { useWorktreeAutoCleanupRunner } from "./worktree_auto_cleanup";

export function WorktreeAutoCleanup() {
  useWorktreeAutoCleanupRunner(true);
  return null;
}
