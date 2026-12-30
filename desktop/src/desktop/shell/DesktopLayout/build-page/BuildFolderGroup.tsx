import { memo, useMemo, useState } from "react";
import {
  FolderOpen,
  GitBranch,
  CircleDot,
  Folder,
  GitPullRequest,
  Link2,
  Pencil,
  Pin,
  PinOff,
  Plus,
  Trash2,
} from "lucide-react";
import {
  IconButton,
  MenuCheckItem,
  MenuItem,
  MenuSeparator,
  MenuSubmenu,
  NavBranch,
  NavList,
  NavRow,
  NavRowEnd,
  NavRowFold,
  NavRowLabel,
  Pressable,
  RowActions,
  RowItem,
  RowTools,
  Text,
  type WorkbenchRow,
} from "@misty/ui";
import type { SpaceProject } from "@misty/work/tasks/project_types";
import type { OpenPlace } from "@/desktop/shell/DesktopLayout/navbar/space_navigation";
import type { TerminalAgentId } from "@/features/agents";
import type { UnifiedSessionStatus } from "@/features/sessions";
import type { BuildCheckoutMode, BuildThread } from "./build_threads";
import type { BuildSidebarThreadNode } from "./build_thread_tree";
import { BuildThreadTreeBranch } from "./BuildSidebarTreeBranch";
import type { LocalRepositoryEntry } from "./repository_registry";
import { ShareWorkspaceItem } from "./shared/ShareWorkspaceItem";
import { StatusDot } from "./BuildThreadRow";

export const BuildFolderGroup = memo(function BuildFolderGroup({
  scope,
  repo,
  hostTag,
  hostOffline = false,
  threads,
  threadTree,
  activeThreadId,
  statusByThread,
  threadSubtitle,
  isThreadOffline,
  threadOfflineName,
  isThreadChildrenOpen,
  onToggleThreadChildren,
  onOpenFolder,
  onNewThread,
  onOpenThread,
  onOpenChildNode,
  onSplitThread,
  onRenameThread,
  onArchiveThread,
  onDeleteThread,
  onShowInFolder,
  onStartFromPullRequest,
  onStartFromIssue,
  onTogglePin,
  onToggleFold,
  onRenameFolder,
  onRemoveFolder,
  sharedRows = [],
  linkedSpaceProjects = [],
  allSpaceProjects = [],
  onLinkSpaceProject,
}: {
  scope: string;
  repo: LocalRepositoryEntry;
  hostTag?: string;
  hostOffline?: boolean;
  threads: readonly BuildThread[];
  /** Multi-level tree of threads and started child agents under this folder. */
  threadTree?: readonly BuildSidebarThreadNode[];
  activeThreadId?: string;
  statusByThread: Readonly<Record<string, UnifiedSessionStatus>>;
  threadSubtitle?: (thread: BuildThread) => string | undefined;
  isThreadOffline?: (thread: BuildThread) => boolean;
  threadOfflineName?: (thread: BuildThread) => string | undefined;
  isThreadChildrenOpen?: (node: BuildSidebarThreadNode) => boolean;
  onToggleThreadChildren?: (node: BuildSidebarThreadNode) => void;
  onOpenFolder(): void;
  onNewThread(mode: BuildCheckoutMode, engine?: TerminalAgentId): void;
  onOpenThread(thread: BuildThread): void;
  onOpenChildNode?: (node: BuildSidebarThreadNode) => void;
  onSplitThread(thread: BuildThread, place: OpenPlace): void;
  onRenameThread(thread: BuildThread): void;
  onArchiveThread(thread: BuildThread): void;
  onDeleteThread(thread: BuildThread): void;
  onShowInFolder(): void;
  onStartFromPullRequest(): void;
  onStartFromIssue(): void;
  onTogglePin(): void;
  onToggleFold(): void;
  onRenameFolder(): void;
  onRemoveFolder(): void;
  /** Multiplayer Shared Workspaces folded directly under this repo. */
  sharedRows?: readonly WorkbenchRow[];
  /** Active-Space projects currently linked to this repo. */
  linkedSpaceProjects?: readonly SpaceProject[];
  /** All active-Space projects available for manual linking. */
  allSpaceProjects?: readonly SpaceProject[];
  /** Manually link (`projectId`), unlink (`""`), or reset to auto-match (`null`). */
  onLinkSpaceProject?(projectId: string | null): void;
}) {
  const [menuOpen, setMenuOpen] = useState(false);
  const open = !repo.folded;

  const nodes = useMemo<readonly BuildSidebarThreadNode[]>(() => {
    if (threadTree) return threadTree;
    return threads.map((thread) => {
      const status = statusByThread?.[thread.id] ?? "idle";
      return {
        id: thread.id,
        kind: "thread" as const,
        title: thread.title,
        engine: thread.engine,
        status,
        subtreeStatus: status,
        descendantCount: 0,
        thread,
        rootThread: thread,
        depth: 0,
        children: [],
      };
    });
  }, [statusByThread, threadTree, threads]);

  let folderStatus: UnifiedSessionStatus = "idle";
  for (const node of nodes) {
    if (node.subtreeStatus === "needs_you") {
      folderStatus = "needs_you";
      break;
    }
    if (node.subtreeStatus === "working") folderStatus = "working";
  }

  const folderActions = () => (
    <>
      <MenuItem icon={Plus} label="New thread" onSelect={() => onNewThread("local")} />
      {repo.isGit ? (
        <MenuItem
          icon={GitBranch}
          label="New worktree thread"
          onSelect={() => onNewThread("worktree")}
        />
      ) : null}
      {repo.isGit && repo.executionHostId === "local" ? (
        <MenuItem
          icon={GitPullRequest}
          label="New thread from a pull request…"
          onSelect={onStartFromPullRequest}
        />
      ) : null}
      {repo.executionHostId === "local" ? (
        <MenuItem
          icon={CircleDot}
          label="New thread from a Linear or Jira issue…"
          onSelect={onStartFromIssue}
        />
      ) : null}
      {repo.executionHostId === "local" ? (
        <MenuItem icon={FolderOpen} label="Show in folder" onSelect={onShowInFolder} />
      ) : null}
      <MenuSeparator />
      <MenuItem
        icon={repo.pinned ? PinOff : Pin}
        label={repo.pinned ? "Unpin" : "Pin"}
        onSelect={onTogglePin}
      />
      <MenuItem icon={Pencil} label="Rename" onSelect={onRenameFolder} />
      {repo.executionHostId === "local" ? (
        <ShareWorkspaceItem
          workspaceId={undefined}
          name={repo.name}
          folder={repo.path}
          isGit={repo.isGit}
        />
      ) : null}
      {onLinkSpaceProject && allSpaceProjects.length > 0 ? (
        <MenuSubmenu icon={Link2} label="Space project">
          {allSpaceProjects.map((project) => {
            const linked = linkedSpaceProjects.some((item) => item.id === project.id);
            return (
              <MenuCheckItem
                key={project.id}
                label={project.name}
                checked={linked}
                closeOnSelect
                onCheckedChange={() => onLinkSpaceProject(linked ? "" : project.id)}
              />
            );
          })}
          {linkedSpaceProjects.length > 0 ? (
            <>
              <MenuSeparator />
              <MenuItem label="Unlink" onSelect={() => onLinkSpaceProject("")} />
            </>
          ) : null}
        </MenuSubmenu>
      ) : null}
      <MenuSeparator />
      <MenuItem icon={Trash2} label="Remove from list" danger onSelect={onRemoveFolder} />
    </>
  );

  const checkChildrenOpen =
    isThreadChildrenOpen ?? ((node: BuildSidebarThreadNode) => !node.thread?.childrenFolded);
  const toggleChildren = onToggleThreadChildren ?? (() => {});

  const hasEntries = nodes.length > 0 || sharedRows.length > 0;

  return (
    <div className="flex flex-col">
      <RowItem hover="row" tone="chrome" data-build-folder={repo.id} className="group/nav-row">
        <Pressable
          type="button"
          className="flex min-w-0 items-center gap-(--ui-row-gap) self-stretch text-left text-control after:absolute after:inset-0 after:rounded-md after:content-['']"
          onClick={() => (nodes.length ? onOpenFolder() : onNewThread("local"))}
          aria-label={hostTag ? `${repo.name}, ${hostTag}` : repo.name}
        >
          <span className="flex shrink-0 items-center justify-center">
            {open ? <FolderOpen /> : <Folder />}
          </span>
          <NavRowLabel bright className="min-w-0 font-medium">
            {repo.name}
          </NavRowLabel>
        </Pressable>
        {hasEntries ? <NavRowFold name={repo.name} open={open} onToggle={onToggleFold} /> : null}
        <NavRowEnd>
          {hostTag ? (
            <Text
              as="span"
              bare
              size="micro"
              tone={hostOffline ? "waiting" : "muted"}
              className="shrink-0"
            >
              {hostOffline ? `${hostTag}, offline` : hostTag}
            </Text>
          ) : null}
          {!open && <StatusDot status={folderStatus} />}
        </NavRowEnd>
        <div className="relative flex shrink-0 items-center justify-end gap-0.5">
          <RowTools reveal={menuOpen ? "always" : hasEntries ? "hold" : "hover"}>
            <IconButton label={`New thread in ${repo.name}`} onClick={() => onNewThread("local")}>
              <Plus />
            </IconButton>
            <RowActions
              label={`${repo.name} actions`}
              width="sm"
              onOpenChange={setMenuOpen}
              className={menuOpen ? "opacity-100" : undefined}
            >
              {folderActions}
            </RowActions>
          </RowTools>
        </div>
      </RowItem>
      {open && sharedRows.length > 0 ? (
        <NavBranch under="glyph">
          <NavList>
            {sharedRows.map((row) => (
              <NavRow
                key={row.id}
                hover="fill"
                current={row.current}
                className="min-w-0 justify-start"
                onClick={row.onOpen}
              >
                {row.icon ? <span className="flex shrink-0">{row.icon}</span> : null}
                <NavRowLabel bright={row.current} className="min-w-0 flex-1">
                  {row.title}
                </NavRowLabel>
                {row.trailingBadge}
              </NavRow>
            ))}
          </NavList>
        </NavBranch>
      ) : null}
      {open && nodes.length > 0 ? (
        <BuildThreadTreeBranch
          scope={scope}
          nodes={nodes}
          activeThreadId={activeThreadId}
          threadSubtitle={threadSubtitle}
          isThreadOffline={isThreadOffline}
          threadOfflineName={threadOfflineName}
          isChildrenOpen={checkChildrenOpen}
          onToggleChildren={toggleChildren}
          onOpenThread={onOpenThread}
          onOpenChildNode={onOpenChildNode}
          onSplitThread={onSplitThread}
          onRenameThread={onRenameThread}
          onArchiveThread={onArchiveThread}
          onDeleteThread={onDeleteThread}
        />
      ) : null}
    </div>
  );
});
