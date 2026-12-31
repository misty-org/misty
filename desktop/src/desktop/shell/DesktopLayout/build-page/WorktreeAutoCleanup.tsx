import { useWorktreeAutoCleanupRunner } from "./worktreeAutoCleanupHelpers";

export function WorktreeAutoCleanup() {
  useWorktreeAutoCleanupRunner(true);
  return null;
}
