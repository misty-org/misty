import {
  CloudUpload,
  FileCode2,
  Folder,
  FolderGit2,
  FolderOpen,
  FolderPlus,
  GitBranch,
  GitBranchPlus,
  GitPullRequest,
  Monitor,
  Pencil,
  SquareArrowOutUpRight,
} from "lucide-react";
import {
  MenuCheckItem,
  MenuItem,
  MenuSeparator,
  MenuSubmenu,
  type PathLineSegment,
} from "@misty-ui/desktop";
import type { BuildThread } from "./buildThreads";
import { RunPlaceItems } from "./machine/RunPlaceItems";
import { requestBuildFoldersEdit, requestWorktreeBranchEdit } from "./worktreePrefs";
import type { WorktreeInfo } from "./worktrees";
import type { WorkspaceFolder } from "./workspaces/workspaceFolder";

/** Where a Build thread works, after its computer: its folder, then its branch. Before it starts, the
 * branch opens the choice between the folder itself and a worktree of its own. A folder without Git
 * offers to set it up, and one without a remote offers to publish it. */
export function buildPlaceSegments({
  thread,
  folder,
  folderName,
  disabled,
  existingWorktrees = [],
  scope,
  onSelectExistingWorktree,
  onInitializeGit,
  onPublish,
  onPullRequest,
  folderActions,
}: {
  thread: BuildThread;
  folder?: WorkspaceFolder;
  folderName: string;
  disabled: boolean;
  existingWorktrees?: WorktreeInfo[];
  scope: string;
  onSelectExistingWorktree?(worktree: WorktreeInfo): void;
  onInitializeGit?(): void;
  onPublish?(): void;
  onPullRequest(): void;
  /** For a folder on this computer. */
  folderActions?: { openInEditor?(): void; show(): void; editScripts(): void };
}): PathLineSegment[] {
  const extras = thread.extraFolders ?? [];
  const folderLabel = extras.length > 0 ? `${folderName} +${extras.length}` : folderName;
  const pullRequest = (
    <MenuItem icon={GitPullRequest} label="Pull request and commits…" onSelect={onPullRequest} />
  );
  const place: PathLineSegment[] = [
    {
      id: "folder",
      icon: Folder,
      label: folderLabel,
      menu: disabled ? undefined : (
        <>
          <MenuItem icon={Folder} label={`${folderName} (Primary)`} disabled />
          {extras.map((extra) => {
            const name = extra.folderPath.split(/[\\/]/).filter(Boolean).pop() ?? extra.folderPath;
            const detail = extra.worktreeBranch ? ` (${extra.worktreeBranch})` : "";
            return (
              <MenuItem
                key={extra.id}
                icon={extra.worktreeMode === "local" ? Folder : FolderGit2}
                label={`${name}${detail}`}
                onSelect={() => requestBuildFoldersEdit.run(thread.id)}
              />
            );
          })}
          <MenuSeparator />
          <MenuItem
            icon={FolderPlus}
            label="Manage folders…"
            onSelect={() => requestBuildFoldersEdit.run(thread.id)}
          />
          {folderActions ? (
            <>
              <MenuSeparator />
              {folderActions.openInEditor ? (
                <MenuItem
                  icon={SquareArrowOutUpRight}
                  label="Open in editor"
                  onSelect={folderActions.openInEditor}
                />
              ) : null}
              <MenuItem icon={FolderOpen} label="Show in folder" onSelect={folderActions.show} />
              <MenuItem
                icon={FileCode2}
                label="Repository scripts…"
                onSelect={folderActions.editScripts}
              />
            </>
          ) : null}
          {/* Without a branch beside it, the folder is the only place for this. */}
          {folder ? null : (
            <>
              <MenuSeparator />
              {pullRequest}
            </>
          )}
        </>
      ),
    },
  ];
  if (!folder) return place;
  const isMachine = thread.worktreeMode === "machine";
  if (!folder.git) {
    if (thread.started || disabled) return place;
    return [
      ...place,
      {
        id: "checkout",
        icon: isMachine ? Monitor : Folder,
        label: isMachine ? "Its own computer" : "This folder",
        menu: (
          <>
            <RunPlaceItems scope={scope} thread={thread} git={false} />
            {onInitializeGit ? (
              <>
                <MenuSeparator />
                <MenuItem icon={GitBranchPlus} label="Initialize Git" onSelect={onInitializeGit} />
              </>
            ) : null}
          </>
        ),
      },
    ];
  }
  const publish = onPublish ? (
    <MenuItem icon={CloudUpload} label="Publish repository…" onSelect={onPublish} />
  ) : null;
  const branch =
    thread.worktreeBranch || folder.git.branch?.replace(/^refs\/heads\//, "") || "HEAD";
  if (thread.started)
    return [
      ...place,
      {
        id: "checkout",
        icon: GitBranch,
        label: branch,
        menu: disabled ? undefined : (
          <>
            {pullRequest}
            {publish}
          </>
        ),
      },
    ];
  const isNewWorktree = thread.worktreeMode === "worktree";
  const isExistingWorktree = thread.worktreeMode === "existing_worktree";
  const worktreeLabel = thread.worktreeBranch
    ? `New worktree (${thread.worktreeBranch}${thread.carryUncommitted ? " +changes" : ""})`
    : thread.carryUncommitted
      ? "New worktree (+changes)"
      : "New worktree";
  const existingLabel = `Worktree (${branch})`;
  const nonMainWorktrees = existingWorktrees.filter((w) => !w.main && !w.bare);
  return [
    ...place,
    {
      id: "checkout",
      icon: isMachine ? Monitor : isNewWorktree || isExistingWorktree ? FolderGit2 : GitBranch,
      label: isMachine
        ? "Its own computer"
        : isNewWorktree
          ? worktreeLabel
          : isExistingWorktree
            ? existingLabel
            : `Local (${branch})`,
      menu: disabled ? undefined : (
        <>
          <RunPlaceItems scope={scope} thread={thread} git branch={branch} />
          {onSelectExistingWorktree ? (
            <MenuSubmenu icon={FolderGit2} label={`Existing worktree (${nonMainWorktrees.length})`}>
              {nonMainWorktrees.length === 0 ? (
                <MenuItem label="No other worktrees on disk" disabled />
              ) : (
                nonMainWorktrees.map((wt) => {
                  const wtBranch = wt.branch?.replace(/^refs\/heads\//, "") || "detached";
                  const wtDir = wt.path.split(/[\\/]/).filter(Boolean).pop() ?? wt.path;
                  return (
                    <MenuCheckItem
                      key={wt.path}
                      label={`${wtBranch} (${wtDir})`}
                      checked={isExistingWorktree && thread.checkoutPath === wt.path}
                      closeOnSelect
                      onCheckedChange={() => onSelectExistingWorktree(wt)}
                    />
                  );
                })
              )}
            </MenuSubmenu>
          ) : null}
          <MenuSeparator />
          <MenuItem
            icon={Pencil}
            label={
              thread.worktreeBranch || thread.baseBranch || thread.carryUncommitted
                ? "Edit worktree branch & source…"
                : "Branch, base & uncommitted changes…"
            }
            onSelect={() => requestWorktreeBranchEdit.run(thread.id)}
          />
          <MenuSeparator />
          {pullRequest}
          {publish}
        </>
      ),
    },
  ];
}
