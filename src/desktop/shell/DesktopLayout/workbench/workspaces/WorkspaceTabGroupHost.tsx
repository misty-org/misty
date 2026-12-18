import { type DragEvent, type ReactNode } from "react";
import { Columns2, Pin, PinOff, Plus, Rows2, X } from "lucide-react";
import {
  DropdownMenu,
  DropdownMenuContent,
  DropdownMenuTrigger,
  IconButton,
  MenuItem,
  MenuSeparator,
  OverflowFadeText,
  SplitHandle,
  SplitPane,
  SplitPanes,
  Text,
  type ResourceSession,
} from "@misty/ui";
import { usePluginPanels } from "@/features/plugins";
import { WorkspaceTabContent, worktreeTabIcon } from "./WorkspaceTabContent";
import { closeExecutionHostTerminal, useExecutionHostId } from "./execution_host_terminal";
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
  const pluginPanels = usePluginPanels();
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
            const Icon = worktreeTabIcon(tab.kind);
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
                    icon={worktreeTabIcon(item.kind)}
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
              {pluginPanels.length > 0 && (
                <>
                  <MenuSeparator />
                  {pluginPanels.map((panel) => (
                    <MenuItem
                      key={panel.panelKey}
                      label={panel.title}
                      onSelect={() =>
                        openWorktreeTab(
                          scope,
                          workspaceId,
                          {
                            kind: "plugin-panel",
                            title: panel.title,
                            target: panel.panelKey,
                          },
                          { groupId: group.id },
                        )
                      }
                    />
                  ))}
                </>
              )}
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
  folder,
  executionHostId,
  sessions = [],
  renderTab,
  onOpenExplorer,
  onOpenReview,
  onStartTerminal,
  onOpenSimulator,
}: {
  scope: string;
  workspaceId: string;
  workspaceName?: string;
  layout: TabGroupLayout;
  folder?: string;
  executionHostId?: string;
  sessions?: readonly ResourceSession[];
  renderTab?(tab: WorktreeTab, groupId: string): ReactNode;
  onOpenExplorer?(): void;
  onOpenReview?(): void;
  onStartTerminal?(): Promise<string | undefined>;
  onOpenSimulator?(): void;
}) {
  const detectedHostId = useExecutionHostId(scope, folder);
  const resolvedHostId = executionHostId ?? detectedHostId;
  const defaultRender = (tab: WorktreeTab, groupId: string) => (
    <WorkspaceTabContent
      scope={scope}
      workspaceId={workspaceId}
      workspaceName={workspaceName}
      groupId={groupId}
      tab={tab}
      folder={folder}
      executionHostId={resolvedHostId}
      sessions={sessions}
      onCloseTab={() => {
        if (tab.kind === "terminal") closeExecutionHostTerminal(scope, tab.target);
        closeWorktreeTab(scope, workspaceId, groupId, tab.id);
      }}
      onOpenExplorer={onOpenExplorer}
      onOpenReview={onOpenReview}
      onStartTerminal={onStartTerminal}
      onOpenSimulator={onOpenSimulator}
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
