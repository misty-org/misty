import { memo, type ReactNode } from "react";
import { MessageSquare, MessagesSquare } from "lucide-react";
import {
  HoverCard,
  NavBranch,
  NavRowEnd,
  NavRowFold,
  NavRowLabel,
  Pressable,
  RowItem,
} from "@misty-ui/desktop";
import type { OpenPlace } from "@/desktop/shell/DesktopLayout/navbar/spaceNavigation";
import { useSideQuestionStore } from "@/features/agents/transcript";
import { SyncStatusDot } from "@/features/sync";
import type { BuildSidebarThreadNode } from "./buildThreadTree";
import type { BuildThread } from "./buildThreads";
import { BuildThreadCard } from "./BuildThreadCard";
import { BuildThreadRow, deepestLevel, rowIndent, StatusDot } from "./BuildThreadRow";
import { engineIcon } from "./workspaces/WorkspaceEngineIcon";

const BuildChildAgentRow = memo(function BuildChildAgentRow({
  node,
  level,
  active,
  hasChildren,
  childrenOpen,
  onToggleChildren,
  onSelect,
}: {
  node: BuildSidebarThreadNode;
  level: number;
  active: boolean;
  hasChildren: boolean;
  childrenOpen: boolean;
  onToggleChildren?: () => void;
  onSelect(): void;
}) {
  const shownStatus = hasChildren && !childrenOpen ? node.subtreeStatus : node.status;

  const row = (
    <RowItem
      hover="row"
      tone="chrome"
      selected={active}
      data-build-thread={node.id}
      data-build-child-agent={node.kind}
      className="group/nav-row"
      style={rowIndent(level)}
    >
      <Pressable
        type="button"
        aria-current={active ? "page" : undefined}
        className="flex min-w-0 items-center gap-(--ui-row-gap) self-stretch text-left text-control after:absolute after:inset-0 after:rounded-md after:content-['']"
        onClick={onSelect}
        aria-label={node.title}
      >
        <span className="flex shrink-0 items-center justify-center">
          {node.engine ? engineIcon(node.engine) : <MessageSquare />}
        </span>
        <NavRowLabel bright={active} className="min-w-0 text-meta">
          {node.title}
        </NavRowLabel>
      </Pressable>
      {hasChildren && onToggleChildren ? (
        <NavRowFold name={node.title} open={childrenOpen} onToggle={onToggleChildren} />
      ) : null}
      <NavRowEnd>
        <StatusDot status={shownStatus} />
      </NavRowEnd>
      <div className="relative flex min-w-5 shrink-0 items-center justify-end gap-0.5">
        <SyncStatusDot itemId={node.id} />
      </div>
    </RowItem>
  );
  const parent = node.rootThread;
  if (!parent) return row;
  return (
    <HoverCard
      card={() => (
        <BuildThreadCard thread={parent} status={shownStatus} startedAgent={node.title} />
      )}
    >
      {row}
    </HoverCard>
  );
});

export const BuildSideChatItem = memo(function BuildSideChatItem({
  conversationId,
  level,
  active,
  onSelect,
}: {
  conversationId: string;
  level: number;
  active: boolean;
  onSelect(): void;
}) {
  const side = useSideQuestionStore((state) => state.byConversation[conversationId]);
  if (!side?.open) return null;
  const latest = side.exchanges.at(-1);
  const label =
    latest?.question.trim() || side.pendingQuestion?.trim() || side.helper?.title || "Side chat";
  const working = side.exchanges.some((item) => item.status === "running");

  return (
    <RowItem
      hover="row"
      tone="chrome"
      selected={active}
      data-build-side-chat={conversationId}
      className="group/nav-row"
      style={rowIndent(level)}
    >
      <Pressable
        type="button"
        className="flex min-w-0 flex-1 items-center gap-(--ui-row-gap) self-stretch text-left text-control after:absolute after:inset-0 after:rounded-md after:content-['']"
        onClick={onSelect}
        aria-label={`Side chat: ${label}`}
      >
        <span className="flex shrink-0 items-center justify-center opacity-75">
          <MessagesSquare aria-hidden="true" />
        </span>
        <NavRowLabel bright={active} className="min-w-0 flex-1 text-meta">
          {label}
        </NavRowLabel>
        <StatusDot status={working ? "working" : "idle"} />
      </Pressable>
    </RowItem>
  );
});

export function BuildThreadTreeBranch({
  scope,
  nodes,
  activeThreadId,
  threadSubtitle,
  isThreadOffline,
  threadOfflineName,
  isChildrenOpen,
  onToggleChildren,
  onOpenThread,
  onOpenChildNode,
  onSplitThread,
  onRenameThread,
  onArchiveThread,
  onDeleteThread,
  level = 1,
  lead,
}: {
  scope?: string;
  nodes: readonly BuildSidebarThreadNode[];
  activeThreadId?: string;
  threadSubtitle?: (thread: BuildThread) => string | undefined;
  isThreadOffline?: (thread: BuildThread) => boolean;
  threadOfflineName?: (thread: BuildThread) => string | undefined;
  isChildrenOpen: (node: BuildSidebarThreadNode) => boolean;
  onToggleChildren: (node: BuildSidebarThreadNode) => void;
  onOpenThread(thread: BuildThread): void;
  onOpenChildNode?: (node: BuildSidebarThreadNode) => void;
  onSplitThread(thread: BuildThread, place: OpenPlace): void;
  onRenameThread(thread: BuildThread): void;
  onArchiveThread(thread: BuildThread): void;
  onDeleteThread(thread: BuildThread): void;
  /** How far in its rows sit: 1 under a folder or top-level pinned thread. */
  level?: number;
  /** Optional leading branch item (e.g. an open side chat) sharing this same branch line. */
  lead?: ReactNode;
}) {
  const sideChats = useSideQuestionStore((state) => state.byConversation);
  if (nodes.length === 0 && !lead) return null;
  return (
    <NavBranch under="glyph" depth={Math.max(0, Math.min(level, deepestLevel) - 1)}>
      {lead}
      {nodes.map((node) => {
        const hasChildren = node.children.length > 0;
        const childrenOpen = hasChildren && isChildrenOpen(node);
        const hasSideChat = Boolean(node.thread && sideChats[node.thread.id]?.open);
        const sideRow =
          node.thread && hasSideChat ? (
            <BuildSideChatItem
              key={`side:${node.thread.id}`}
              conversationId={node.thread.id}
              level={level + 1}
              active={false}
              onSelect={() => onOpenThread(node.thread!)}
            />
          ) : null;
        return (
          <div key={node.id} className="flex flex-col" data-thread-tree-node={node.id}>
            {node.thread ? (
              <BuildThreadRow
                scope={scope}
                thread={node.thread}
                level={level}
                status={node.status}
                active={node.id === activeThreadId}
                subtitle={threadSubtitle?.(node.thread)}
                hostOffline={isThreadOffline?.(node.thread)}
                hostOfflineName={threadOfflineName?.(node.thread)}
                hasChildren={hasChildren}
                childrenOpen={childrenOpen}
                collapsedStatus={node.subtreeStatus}
                onToggleChildren={hasChildren ? () => onToggleChildren(node) : undefined}
                onSelect={() => onOpenThread(node.thread!)}
                onSplit={(place) => onSplitThread(node.thread!, place)}
                onRename={() => onRenameThread(node.thread!)}
                onArchive={() => onArchiveThread(node.thread!)}
                onDelete={() => onDeleteThread(node.thread!)}
              />
            ) : (
              <BuildChildAgentRow
                node={node}
                level={level}
                active={node.id === activeThreadId}
                hasChildren={hasChildren}
                childrenOpen={childrenOpen}
                onToggleChildren={hasChildren ? () => onToggleChildren(node) : undefined}
                onSelect={() => onOpenChildNode?.(node)}
              />
            )}
            {childrenOpen || sideRow ? (
              <BuildThreadTreeBranch
                scope={scope}
                nodes={childrenOpen ? node.children : []}
                lead={sideRow}
                activeThreadId={activeThreadId}
                threadSubtitle={threadSubtitle}
                isThreadOffline={isThreadOffline}
                threadOfflineName={threadOfflineName}
                isChildrenOpen={isChildrenOpen}
                onToggleChildren={onToggleChildren}
                onOpenThread={onOpenThread}
                onOpenChildNode={onOpenChildNode}
                onSplitThread={onSplitThread}
                onRenameThread={onRenameThread}
                onArchiveThread={onArchiveThread}
                onDeleteThread={onDeleteThread}
                level={level + 1}
              />
            ) : null}
          </div>
        );
      })}
    </NavBranch>
  );
}
