import { memo, useState } from "react";
import {
  Archive,
  Columns2,
  FolderOpen,
  GitBranch,
  MessageSquare,
  PanelBottom,
  PanelLeft,
  PanelRight,
  PanelTop,
  Pencil,
  Pin,
  PinOff,
  Plus,
  Trash2,
} from "lucide-react";
import {
  FoldChevron,
  IconButton,
  MenuItem,
  MenuSeparator,
  MenuSubmenu,
  NavBranch,
  NavRowLabel,
  OverflowFadeText,
  Pressable,
  RowActions,
  RowItem,
  RowTools,
  Text,
  cn,
  useTouch,
} from "@misty/ui";
import type { OpenPlace } from "@/desktop/shell/DesktopLayout/space_navigation";
import type { TerminalAgentId } from "@/features/agents";
import type { UnifiedSessionStatus } from "@/features/sessions";
import { WorkspaceDot } from "@/features/work/WorkspaceDot";
import type { BuildCheckoutMode, BuildThread } from "./build_threads";
import { NewThreadModelPopover } from "./NewThreadModelPopover";
import type { LocalRepositoryEntry } from "./repository_registry";
import { ShareWorkspaceItem } from "./shared/ShareWorkspaceItem";
import { engineIcon } from "./workspaces/WorkspaceEngineIcon";

export function StatusDot({ status }: { status: UnifiedSessionStatus }) {
  if (status === "idle") return null;
  return (
    <span
      data-status-dot={status === "working" ? "running" : "waiting"}
      aria-label={status === "working" ? "Working" : "Needs you"}
      className={cn(
        "size-1.5 shrink-0 rounded-full",
        status === "working" ? "bg-tone-green" : "bg-tone-amber",
      )}
    />
  );
}

/** What a thread offers wherever it is named: its row in the sidebar and its own header. */
export function BuildThreadItems({
  onRename,
  onArchive,
  onDelete,
}: {
  onRename(): void;
  onArchive(): void;
  onDelete(): void;
}) {
  return (
    <>
      <MenuItem icon={Pencil} label="Rename" onSelect={onRename} />
      <MenuItem icon={Archive} label="Archive" onSelect={onArchive} />
      <MenuItem icon={Trash2} label="Delete" danger onSelect={onDelete} />
    </>
  );
}

export const BuildThreadRow = memo(function BuildThreadRow({
  thread,
  status,
  active,
  subtitle,
  nested = true,
  onSelect,
  onSplit,
  onRename,
  onArchive,
  onDelete,
}: {
  thread: BuildThread;
  status: UnifiedSessionStatus;
  active: boolean;
  subtitle?: string;
  nested?: boolean;
  onSelect(): void;
  onSplit(place: OpenPlace): void;
  onRename(): void;
  onArchive(): void;
  onDelete(): void;
}) {
  const touch = useTouch();
  const [menuOpen, setMenuOpen] = useState(false);

  const actions = () => (
    <>
      <MenuSubmenu icon={Columns2} label="Split">
        <MenuItem icon={PanelRight} label="Split right" onSelect={() => onSplit("right")} />
        <MenuItem icon={PanelLeft} label="Split left" onSelect={() => onSplit("left")} />
        <MenuItem icon={PanelBottom} label="Split down" onSelect={() => onSplit("down")} />
        <MenuItem icon={PanelTop} label="Split up" onSelect={() => onSplit("up")} />
      </MenuSubmenu>
      <MenuSeparator />
      <BuildThreadItems onRename={onRename} onArchive={onArchive} onDelete={onDelete} />
    </>
  );

  return (
    <RowItem
      hover="row"
      tone="chrome"
      selected={active}
      data-build-thread={thread.id}
      className={cn("group/nav-row", nested && "ms-4.5")}
    >
      <Pressable
        type="button"
        aria-current={active ? "page" : undefined}
        className="flex min-w-0 flex-1 items-center gap-(--ui-row-gap) self-stretch text-left text-control after:absolute after:inset-0 after:rounded-md after:content-['']"
        onClick={onSelect}
        aria-label={subtitle ? `${thread.title}, ${subtitle}` : thread.title}
      >
        <span className="flex shrink-0 items-center justify-center">
          {thread.engine ? engineIcon(thread.engine) : <MessageSquare />}
        </span>
        <NavRowLabel bright={active} className="min-w-0 flex-1 text-meta">
          {thread.title}
        </NavRowLabel>
        {thread.worktreeBranch ? (
          <Text as="span" bare size="micro" tone="muted" className="max-w-24 shrink-0">
            <OverflowFadeText>{thread.worktreeBranch}</OverflowFadeText>
          </Text>
        ) : subtitle ? (
          <Text as="span" bare size="micro" tone="muted" className="max-w-24 shrink-0">
            <OverflowFadeText>{subtitle}</OverflowFadeText>
          </Text>
        ) : null}
        <StatusDot status={status} />
      </Pressable>
      <div className={cn("relative flex shrink-0 items-center justify-end", !touch && "w-6")}>
        <RowTools reveal={menuOpen ? "always" : "hover"}>
          <RowActions
            label={`${thread.title} actions`}
            width="sm"
            onOpenChange={setMenuOpen}
            className={menuOpen ? "opacity-100" : undefined}
          >
            {actions}
          </RowActions>
        </RowTools>
      </div>
    </RowItem>
  );
});

export const BuildFolderGroup = memo(function BuildFolderGroup({
  scope,
  repo,
  hostTag,
  threads,
  activeThreadId,
  statusByThread,
  onOpenFolder,
  onNewThread,
  onOpenThread,
  onSplitThread,
  onRenameThread,
  onArchiveThread,
  onDeleteThread,
  onShowInFolder,
  onTogglePin,
  onToggleFold,
  onRenameFolder,
  onRemoveFolder,
}: {
  scope: string;
  repo: LocalRepositoryEntry;
  hostTag?: string;
  threads: readonly BuildThread[];
  activeThreadId?: string;
  statusByThread: Readonly<Record<string, UnifiedSessionStatus>>;
  onOpenFolder(): void;
  onNewThread(mode: BuildCheckoutMode, engine?: TerminalAgentId): void;
  onOpenThread(thread: BuildThread): void;
  onSplitThread(thread: BuildThread, place: OpenPlace): void;
  onRenameThread(thread: BuildThread): void;
  onArchiveThread(thread: BuildThread): void;
  onDeleteThread(thread: BuildThread): void;
  onShowInFolder(): void;
  onTogglePin(): void;
  onToggleFold(): void;
  onRenameFolder(): void;
  onRemoveFolder(): void;
}) {
  const touch = useTouch();
  const [menuOpen, setMenuOpen] = useState(false);
  const [pickerOpen, setPickerOpen] = useState(false);
  const [pickerMode, setPickerMode] = useState<BuildCheckoutMode>("local");
  const open = !repo.folded;

  const openNewThreadPicker = (mode: BuildCheckoutMode) => {
    setPickerMode(mode);
    setPickerOpen(true);
  };

  let folderStatus: UnifiedSessionStatus = "idle";
  for (const thread of threads) {
    const status = statusByThread?.[thread.id] ?? "idle";
    if (status === "needs_you") {
      folderStatus = "needs_you";
      break;
    }
    if (status === "working") folderStatus = "working";
  }

  const folderActions = () => (
    <>
      <MenuItem icon={Plus} label="New thread" onSelect={() => openNewThreadPicker("local")} />
      {repo.isGit ? (
        <MenuItem
          icon={GitBranch}
          label="New worktree thread"
          onSelect={() => openNewThreadPicker("worktree")}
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
      <MenuSeparator />
      <MenuItem icon={Trash2} label="Remove from list" danger onSelect={onRemoveFolder} />
    </>
  );

  return (
    <div className="flex flex-col">
      <RowItem hover="row" tone="chrome" data-build-folder={repo.id} className="group/nav-row">
        <Pressable
          type="button"
          className="flex min-w-0 flex-1 items-center gap-(--ui-row-gap) self-stretch text-left text-control after:absolute after:inset-0 after:rounded-md after:content-['']"
          onClick={onOpenFolder}
          aria-label={hostTag ? `${repo.name}, ${hostTag}` : repo.name}
        >
          <span className="flex shrink-0 items-center justify-center">
            <WorkspaceDot seed={repo.name || repo.id} />
          </span>
          <NavRowLabel className="min-w-0 flex-1">{repo.name}</NavRowLabel>
          {hostTag ? (
            <Text as="span" bare size="micro" tone="muted" className="shrink-0">
              {hostTag}
            </Text>
          ) : null}
          {!open && <StatusDot status={folderStatus} />}
        </Pressable>
        <div className="relative flex shrink-0 items-center justify-end gap-0.5">
          <RowTools reveal={menuOpen || pickerOpen || touch ? "always" : "hover"}>
            <NewThreadModelPopover
              scope={scope}
              open={pickerOpen}
              onOpenChange={(next) => {
                if (next) setPickerMode("local");
                setPickerOpen(next);
              }}
              folderPath={repo.path}
              onSelect={(engine) => onNewThread(pickerMode, engine)}
            >
              <IconButton label={`New thread in ${repo.name}`}>
                <Plus />
              </IconButton>
            </NewThreadModelPopover>
            <RowActions
              label={`${repo.name} actions`}
              width="sm"
              onOpenChange={setMenuOpen}
              className={menuOpen ? "opacity-100" : undefined}
            >
              {folderActions}
            </RowActions>
          </RowTools>
          {threads.length > 0 ? (
            <Pressable
              wash="text"
              aria-label={(open ? "Collapse " : "Expand ") + repo.name}
              aria-expanded={open}
              onClick={onToggleFold}
              className="flex size-6 shrink-0 items-center justify-center rounded text-cream-muted hover:text-cream focus-visible:text-cream"
            >
              <FoldChevron open={open} />
            </Pressable>
          ) : null}
        </div>
      </RowItem>
      {open && threads.length > 0 ? (
        <NavBranch under="glyph">
          {threads.map((thread) => (
            <BuildThreadRow
              key={thread.id}
              thread={thread}
              status={statusByThread?.[thread.id] ?? "idle"}
              active={thread.id === activeThreadId}
              onSelect={() => onOpenThread(thread)}
              onSplit={(place) => onSplitThread(thread, place)}
              onRename={() => onRenameThread(thread)}
              onArchive={() => onArchiveThread(thread)}
              onDelete={() => onDeleteThread(thread)}
            />
          ))}
        </NavBranch>
      ) : null}
    </div>
  );
});
