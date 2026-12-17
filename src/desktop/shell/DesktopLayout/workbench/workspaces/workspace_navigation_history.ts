// Adapted from Orca 298e0587 store/slices/ui/workspace-navigation-history.ts.
// MIT © 2026 Lovecast Inc. Each scoped WorkspaceCommands mount owns its own stack.
import { useLayoutEffect, useState } from "react";
import { useShortcutHandler } from "@/features/shortcuts";

const MAX_HISTORY = 50;
export type WorktreeHistory = { worktreeNavHistory: string[]; worktreeNavHistoryIndex: number };
export const emptyWorktreeHistory: WorktreeHistory = {
  worktreeNavHistory: [],
  worktreeNavHistoryIndex: -1,
};

export function appendHistoryEntry(s: WorktreeHistory, entry: string): WorktreeHistory {
  // Deduplicate only against the current entry so A → B → A remains traversable.
  const current = s.worktreeNavHistory[s.worktreeNavHistoryIndex];
  if (!entry || current === entry) return s;
  const truncated = s.worktreeNavHistory.slice(0, s.worktreeNavHistoryIndex + 1);
  truncated.push(entry);
  let nextIndex = s.worktreeNavHistoryIndex + 1;
  if (truncated.length > MAX_HISTORY) {
    const evict = truncated.length - MAX_HISTORY;
    truncated.splice(0, evict);
    nextIndex = Math.max(0, nextIndex - evict);
  }
  return { worktreeNavHistory: truncated, worktreeNavHistoryIndex: nextIndex };
}

export function findLiveWorktreeHistoryIndex(
  state: WorktreeHistory,
  current: string | undefined,
  live: ReadonlySet<string>,
  delta: -1 | 1,
): number | null {
  // A non-workspace tab has separate pane history. Back there returns to
  // the last workspace, while Forward advances from the parked position.
  const start =
    !current && delta === -1
      ? state.worktreeNavHistoryIndex
      : state.worktreeNavHistoryIndex + delta;
  for (let i = start; i >= 0 && i < state.worktreeNavHistory.length; i += delta) {
    const id = state.worktreeNavHistory[i]!;
    if (id !== current && live.has(id)) return i;
  }
  return null;
}

function useWorkspaceDigit(
  number: number,
  enabled: boolean,
  id: string | undefined,
  visit: (id: string) => void,
) {
  useShortcutHandler(
    "workspace.local_" + number,
    () => {
      if (!id) return false;
      visit(id);
    },
    enabled && !!id,
  );
}

export function useWorktreeNavigation(
  activeId: string | undefined,
  ordered: readonly { id: string; archived?: boolean }[],
  enabled: boolean,
  visit: (id: string) => void,
) {
  const [history, setHistory] = useState(emptyWorktreeHistory);
  useLayoutEffect(() => {
    if (activeId) setHistory((previous) => appendHistoryEntry(previous, activeId));
  }, [activeId]);
  const live = new Set(ordered.filter((row) => !row.archived).map((row) => row.id));
  const back = findLiveWorktreeHistoryIndex(history, activeId, live, -1);
  const forward = findLiveWorktreeHistoryIndex(history, activeId, live, 1);
  const go = (index: number | null) => {
    if (index === null) return false;
    const id = history.worktreeNavHistory[index];
    if (!id || !live.has(id)) return false;
    visit(id);
    setHistory({ ...history, worktreeNavHistoryIndex: index });
  };
  useShortcutHandler("workspace.worktree_back", () => go(back), enabled && back !== null);
  useShortcutHandler("workspace.worktree_forward", () => go(forward), enabled && forward !== null);
  const ids = [...live];
  useWorkspaceDigit(1, enabled, ids[0], visit);
  useWorkspaceDigit(2, enabled, ids[1], visit);
  useWorkspaceDigit(3, enabled, ids[2], visit);
  useWorkspaceDigit(4, enabled, ids[3], visit);
  useWorkspaceDigit(5, enabled, ids[4], visit);
  useWorkspaceDigit(6, enabled, ids[5], visit);
  useWorkspaceDigit(7, enabled, ids[6], visit);
  useWorkspaceDigit(8, enabled, ids[7], visit);
  useWorkspaceDigit(9, enabled, ids[8], visit);
}
