import { type DragEvent, type ReactNode } from "react";
import {
  Bot,
  Columns2,
  FileCode2,
  FileDiff,
  FileSpreadsheet,
  FileText,
  GitBranch,
  GitMerge,
  GitPullRequest,
  Globe,
  Hash,
  LayoutGrid,
  MessageSquare,
  PenTool,
  Pin,
  PinOff,
  Plus,
  Presentation,
  Rows2,
  ShieldCheck,
  Smartphone,
  SquareTerminal,
  Users,
  X,
} from "lucide-react";
import {
  DropdownMenu,
  DropdownMenuContent,
  DropdownMenuTrigger,
  EmptyState,
  IconButton,
  MenuItem,
  MenuSeparator,
  OverflowFadeText,
  SplitHandle,
  SplitPane,
  SplitPanes,
  Text,
} from "@misty/ui";
import {
  closeWorktreeTab,
  focusWorktreeTab,
  moveWorktreeTab,
  openWorktreeTab,
  resizeWorktreeSplit,
  splitWorktreeGroup,
  togglePinWorktreeTab,
  type TabGroup,
  type TabGroupLayout,
  type TabGroupSplit,
  type WorktreeTab,
  type WorktreeTabKind,
} from "./workspace_tab_groups";

const TAB_DRAG_MIME = "application/x-misty-worktree-tab";

function tabIcon(kind: WorktreeTabKind) {
  switch (kind) {
    case "terminal":
      return SquareTerminal;
    case "editor":
      return FileCode2;
    case "diff":
      return FileDiff;
    case "conflict-review":
      return GitMerge;
    case "check-details":
      return ShieldCheck;
    case "git-graph":
      return GitBranch;
    case "pull-request":
      return GitPullRequest;
    case "agent-session":
      return Bot;
    case "browser":
      return Globe;
    case "simulator":
      return Smartphone;
    case "room":
      return Users;
    case "doc":
      return FileText;
    case "sheet":
      return FileSpreadsheet;
    case "slide":
      return Presentation;
    case "canvas":
      return LayoutGrid;
    case "whiteboard":
      return PenTool;
    case "channel":
      return Hash;
    case "dm":
      return MessageSquare;
  }
}

const QUICK_OPEN_KINDS: Array<{ kind: WorktreeTabKind; label: string }> = [
  { kind: "terminal", label: "Terminal" },
  { kind: "agent-session", label: "Agent session" },
  { kind: "editor", label: "Editor" },
  { kind: "diff", label: "Diff review" },
  { kind: "browser", label: "Browser" },
  { kind: "simulator", label: "Simulator" },
  { kind: "doc", label: "Document" },
  { kind: "whiteboard", label: "Whiteboard" },
];

function TabGroupPane({
  scope,
  workspaceId,
  group,
  focused,
  renderTab,
}: {
  scope: string;
  workspaceId: string;
  group: TabGroup;
  focused: boolean;
  renderTab(tab: WorktreeTab, groupId: string): ReactNode;
}) {
  const activeTab =
    group.tabs.find((tab) => tab.id === group.activeTabId) ?? group.tabs[0] ?? null;

  function onDrop(event: DragEvent<HTMLDivElement>) {
    const raw = event.dataTransfer.getData(TAB_DRAG_MIME);
    if (!raw) return;
    event.preventDefault();
    try {
      const { fromGroupId, tabId } = JSON.parse(raw) as { fromGroupId: string; tabId: string };
      if (!fromGroupId || !tabId) return;
      const rect = event.currentTarget.getBoundingClientRect();
      const inRightEdge = rect.width > 0 && event.clientX >= rect.left + rect.width * 0.8;
      const inBottomEdge = rect.height > 0 && event.clientY >= rect.top + rect.height * 0.8;
      if (inRightEdge || inBottomEdge) {
        const direction = inRightEdge ? "horizontal" : "vertical";
        if (fromGroupId === group.id) {
          splitWorktreeGroup(scope, workspaceId, group.id, direction, tabId);
        } else {
          const nextGroupId = splitWorktreeGroup(scope, workspaceId, group.id, direction);
          if (nextGroupId) moveWorktreeTab(scope, workspaceId, fromGroupId, tabId, nextGroupId);
        }
        return;
      }
      if (fromGroupId !== group.id) {
        moveWorktreeTab(scope, workspaceId, fromGroupId, tabId, group.id);
      }
    } catch {
      // Ignore malformed payloads.
    }
  }

  return (
    <div
      data-worktree-group={group.id}
      data-focused={focused || undefined}
      className="flex min-h-0 min-w-0 flex-1 flex-col bg-[var(--surface-canvas)]"
      onDragOver={(event) => {
        if (event.dataTransfer.types.includes(TAB_DRAG_MIME)) event.preventDefault();
      }}
      onDrop={onDrop}
    >
      <div
        role="tablist"
        aria-label="Workspace tabs"
        className="flex h-9 shrink-0 items-center justify-between gap-1 border-b border-[var(--border)] bg-[var(--surface-panel)] px-1"
      >
        <div className="flex min-w-0 flex-1 items-center gap-0.5 overflow-x-auto">
          {group.tabs.map((tab) => {
            const Icon = tabIcon(tab.kind);
            const selected = tab.id === activeTab?.id;
            return (
              <div
                key={tab.id}
                role="tab"
                aria-selected={selected}
                draggable
                onDragStart={(event) => {
                  event.dataTransfer.setData(
                    TAB_DRAG_MIME,
                    JSON.stringify({ fromGroupId: group.id, tabId: tab.id }),
                  );
                }}
                onClick={() => focusWorktreeTab(scope, workspaceId, group.id, tab.id)}
                className={
                  selected
                    ? "group flex h-7 shrink-0 cursor-pointer items-center gap-1.5 rounded-[var(--radius-sm)] bg-[var(--surface-canvas)] px-2 text-caption font-medium text-[var(--fg)] [&_svg]:size-3.5 [&_svg]:shrink-0"
                    : "group flex h-7 shrink-0 cursor-pointer items-center gap-1.5 rounded-[var(--radius-sm)] px-2 text-caption text-[var(--fg-muted)] hover:bg-[var(--surface-hover)] hover:text-[var(--fg)] [&_svg]:size-3.5 [&_svg]:shrink-0"
                }
              >
                <Icon aria-hidden="true" />
                <OverflowFadeText
                  className={tab.preview ? "max-w-36 italic" : "max-w-36"}
                >
                  {tab.title}
                </OverflowFadeText>
                {tab.pinned && <Pin aria-hidden="true" />}
                <IconButton
                  size="sm"
                  label={`Close ${tab.title}`}
                  onClick={(event) => {
                    event.stopPropagation();
                    closeWorktreeTab(scope, workspaceId, group.id, tab.id);
                  }}
                >
                  <X />
                </IconButton>
              </div>
            );
          })}
        </div>
        <div className="flex shrink-0 items-center gap-0.5">
          {activeTab && (
            <>
              <IconButton
                label={activeTab.pinned ? "Unpin tab" : "Pin tab"}
                onClick={() => togglePinWorktreeTab(scope, workspaceId, group.id, activeTab.id)}
              >
                {activeTab.pinned ? <PinOff /> : <Pin />}
              </IconButton>
              <IconButton
                label="Split right"
                onClick={() =>
                  splitWorktreeGroup(scope, workspaceId, group.id, "horizontal", activeTab.id)
                }
              >
                <Columns2 />
              </IconButton>
              <IconButton
                label="Split down"
                onClick={() =>
                  splitWorktreeGroup(scope, workspaceId, group.id, "vertical", activeTab.id)
                }
              >
                <Rows2 />
              </IconButton>
            </>
          )}
          <DropdownMenu>
            <DropdownMenuTrigger asChild>
              <IconButton label="Open workspace tab">
                <Plus />
              </IconButton>
            </DropdownMenuTrigger>
            <DropdownMenuContent align="end">
              {QUICK_OPEN_KINDS.map((item, idx) => (
                <div key={item.kind}>
                  {idx === 6 && <MenuSeparator />}
                  <MenuItem
                    icon={tabIcon(item.kind)}
                    label={item.label}
                    onSelect={() =>
                      openWorktreeTab(
                        scope,
                        workspaceId,
                        {
                          kind: item.kind,
                          title: item.label,
                          ...(item.kind === "agent-session" ? { viewMode: "chat" as const } : {}),
                        },
                        { groupId: group.id },
                      )
                    }
                  />
                </div>
              ))}
            </DropdownMenuContent>
          </DropdownMenu>
        </div>
      </div>
      <div className="flex min-h-0 min-w-0 flex-1 flex-col overflow-hidden">
        {activeTab ? (
          renderTab(activeTab, group.id)
        ) : (
          <div className="flex flex-1 items-center justify-center p-4">
            <Text size="meta" tone="muted">
              No tab selected in this group.
            </Text>
          </div>
        )}
      </div>
    </div>
  );
}

function SplitTreeNode({
  scope,
  workspaceId,
  layout,
  node,
  renderTab,
}: {
  scope: string;
  workspaceId: string;
  layout: TabGroupLayout;
  node: TabGroupSplit;
  renderTab(tab: WorktreeTab, groupId: string): ReactNode;
}) {
  if (node.kind === "group") {
    const group = layout.groups[node.groupId];
    if (!group) return null;
    return (
      <TabGroupPane
        scope={scope}
        workspaceId={workspaceId}
        group={group}
        focused={layout.focusedGroupId === group.id}
        renderTab={renderTab}
      />
    );
  }

  return (
    <SplitPanes
      direction={node.direction}
      onLayout={(sizes) => {
        if (sizes[0] !== undefined && Math.abs(sizes[0] / 100 - node.ratio) > 0.005) {
          resizeWorktreeSplit(scope, workspaceId, node.id, sizes[0] / 100);
        }
      }}
      className="flex min-h-0 min-w-0 flex-1"
    >
      <SplitPane
        defaultSize={Math.round(node.ratio * 100)}
        minSize={15}
        className="flex min-h-0 min-w-0"
      >
        <SplitTreeNode
          scope={scope}
          workspaceId={workspaceId}
          layout={layout}
          node={node.first}
          renderTab={renderTab}
        />
      </SplitPane>
      <SplitHandle
        direction={node.direction}
        label={node.direction === "horizontal" ? "Resize horizontal split" : "Resize vertical split"}
        seam
        onDoubleClick={() => resizeWorktreeSplit(scope, workspaceId, node.id, 0.5)}
      />
      <SplitPane
        defaultSize={Math.round((1 - node.ratio) * 100)}
        minSize={15}
        className="flex min-h-0 min-w-0"
      >
        <SplitTreeNode
          scope={scope}
          workspaceId={workspaceId}
          layout={layout}
          node={node.second}
          renderTab={renderTab}
        />
      </SplitPane>
    </SplitPanes>
  );
}

export function WorkspaceTabGroupHost({
  scope,
  workspaceId,
  workspaceName,
  layout,
  renderTab,
  onOpenExplorer,
  onOpenReview,
  onOpenTerminal,
  onOpenSimulator,
}: {
  scope: string;
  workspaceId: string;
  workspaceName?: string;
  layout: TabGroupLayout;
  renderTab?(tab: WorktreeTab, groupId: string): ReactNode;
  onOpenExplorer?(): void;
  onOpenReview?(): void;
  onOpenTerminal?(): void;
  onOpenSimulator?(): void;
}) {
  const defaultRender = (tab: WorktreeTab) => (
    <EmptyState
      icon={tabIcon(tab.kind)}
      title={tab.title}
      line={tab.target || `${tab.kind} tab${workspaceName ? ` in ${workspaceName}` : ""}`}
      action={
        tab.kind === "editor" && onOpenExplorer
          ? { label: "Open explorer", onClick: onOpenExplorer }
          : tab.kind === "diff" && onOpenReview
            ? { label: "Review changes", onClick: onOpenReview }
            : tab.kind === "terminal" && onOpenTerminal
              ? { label: "Open terminal", onClick: onOpenTerminal }
              : tab.kind === "simulator" && onOpenSimulator
                ? { label: "Open simulator", onClick: onOpenSimulator }
                : undefined
      }
    />
  );
  return (
    <div data-worktree-tab-host="" className="flex min-h-0 min-w-0 flex-1 flex-col">
      <SplitTreeNode
        scope={scope}
        workspaceId={workspaceId}
        layout={layout}
        node={layout.root}
        renderTab={renderTab ?? defaultRender}
      />
    </div>
  );
}
