import { Archive, Bot, FolderOpen, GitBranch, Pencil, Trash2 } from "lucide-react";
import { MenuItem, MenuSeparator, type WorkbenchRow } from "@misty/ui";
import {
  checkoutBranch,
  checkoutName,
  checkoutNote,
  checkoutTitle,
} from "@misty/work/workspaces/worktree_names";
import type { WorkspaceView } from "@/features/app-windows";
import { hasTauriInternals } from "@/shared/platform/tauri";
import { openWorkPage } from "@/desktop/shell/DesktopLayout/space_navigation";
import { MoveToSpaceMenu } from "./MoveToSpaceMenu";
import { OpenElsewhere } from "./ProjectRow";
import type { LocalRepositoryEntry } from "./repository_registry";
import { ShareWorkspaceItem } from "./shared/ShareWorkspaceItem";
import { requestWorkspace, workspacePath, type LocalWorkspaceEntry } from "./workspaces/catalog";
import { takeOffList } from "./workspaces/take_off_list";
import type { WorkspaceCardInfo } from "./workspaces/workspace_cards";
import type { useWorktrees } from "./worktrees";

type Worktree = ReturnType<typeof useWorktrees>["rows"][number]["worktrees"][number];

/** A repository's checkout in the Work sidebar, with the workspace opened on it if there is one. */
export function buildWorktreeRow({
  scope,
  repo,
  tree,
  matched,
  card,
  current,
  sessionCount,
  onOpen,
  onVisitFolder,
  onRequestDelete,
}: {
  scope: string;
  repo: LocalRepositoryEntry;
  tree: Worktree;
  matched: LocalWorkspaceEntry | undefined;
  card: WorkspaceCardInfo | undefined;
  current: boolean;
  sessionCount: number;
  onOpen(view: WorkspaceView): void;
  onVisitFolder(path: string): Promise<void>;
  onRequestDelete(target: { title: string; what: string; onConfirm(): void }): void;
}): WorkbenchRow {
  const branch = checkoutBranch(tree);
  const running = Boolean(card?.sessions.some((s) => s.state === "working"));
  const waiting = Boolean(card?.sessions.some((s) => s.state === "blocked"));
  const statusDot: WorkbenchRow["statusDot"] = running
    ? "running"
    : waiting
      ? "waiting"
      : undefined;
  const terminal = !tree.prunable && !tree.bare;
  const worktreeTitle = checkoutName(repo.name, branch, matched?.name);
  return {
    id: `tree:${repo.id}:${tree.path}`,
    depth: 1,
    title: worktreeTitle,
    detail: checkoutNote(tree),
    keywords: `${repo.name} ${tree.path}`,
    icon: <GitBranch />,
    current,
    statusDot,
    count: sessionCount,
    onOpen: () => {
      if (matched) {
        openWorkPage(workspacePath(null, matched.id), onOpen);
      } else if (terminal && hasTauriInternals()) {
        requestWorkspace.run(scope, {
          kind: "new",
          folder: tree.path,
          suggestedName: checkoutTitle(repo.name, branch),
        });
      } else {
        void onVisitFolder(tree.path);
      }
    },
    actions: () => (
      <>
        {matched && terminal && (
          <MenuItem
            icon={Bot}
            label="Start agent"
            onSelect={() =>
              requestWorkspace.run(scope, {
                kind: "card",
                action: "agent",
                id: matched.id,
                path: tree.path,
              })
            }
          />
        )}
        <MenuItem
          icon={FolderOpen}
          label="Show in folder"
          onSelect={() => void onVisitFolder(tree.path)}
        />
        {matched && <OpenElsewhere route={workspacePath(null, matched.id)} onOpen={onOpen} />}
        {matched && (
          <>
            <ShareWorkspaceItem
              workspaceId={matched.id}
              name={worktreeTitle}
              folder={tree.path}
              isGit
            />
            <MoveToSpaceMenu scope={scope} id={matched.id} name={worktreeTitle} />
            <MenuSeparator />
            <MenuItem
              icon={Pencil}
              label="Rename"
              onSelect={() => requestWorkspace.run(scope, { kind: "edit", id: matched.id })}
            />
            <MenuItem
              icon={Archive}
              label="Remove from list"
              onSelect={() => void takeOffList(scope, "archive", matched.id)}
            />
            <MenuItem
              icon={Trash2}
              label="Delete"
              danger
              onSelect={() => {
                onRequestDelete({
                  title: `Delete “${worktreeTitle}”?`,
                  what: "This removes the workspace entry from Misty. Files on disk are not deleted.",
                  onConfirm: () => void takeOffList(scope, "delete", matched.id),
                });
              }}
            />
          </>
        )}
      </>
    ),
  };
}
