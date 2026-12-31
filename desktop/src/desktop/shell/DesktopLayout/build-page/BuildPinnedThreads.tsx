import { Fragment } from "react";
import { NavGroupHeading, reorderIds, usePointerReorder } from "@misty-ui/desktop";
import type { UnifiedSessionStatus } from "@/features/sessions";
import type { OpenPlace } from "@/desktop/shell/DesktopLayout/navbar/spaceNavigation";
import { buildThreadPath, type BuildThread } from "./buildThreads";
import type { BuildSidebarThreadNode } from "./buildThreadTree";
import { reorderPinnedBuildThreads } from "./buildThreadActions";
import { BuildThreadRow } from "./BuildThreadRow";
import { BuildSideChatItem, BuildThreadTreeBranch } from "./BuildSidebarTreeBranch";
import { useSideQuestionStore } from "@/features/agents/transcript";
import { archiveChats } from "./list/ArchiveChat";
import type { LocalRepositoryEntry } from "./repositoryRegistry";

/** The pinned chats, each with the agents it started, in the order the person gave them. */
export function BuildPinnedThreads({
  scope,
  threads,
  nodes,
  repos,
  activeThreadId,
  statusByThread,
  isThreadOffline,
  threadOfflineName,
  isChildrenOpen,
  onToggleChildren,
  onOpenThread,
  onOpenChildNode,
  onSplitThread,
  onRenameThread,
  onDeleteThread,
}: {
  scope: string;
  threads: readonly BuildThread[];
  nodes: ReadonlyMap<string, BuildSidebarThreadNode>;
  repos: readonly LocalRepositoryEntry[];
  activeThreadId?: string;
  statusByThread: Readonly<Record<string, UnifiedSessionStatus>>;
  isThreadOffline(thread: BuildThread): boolean;
  threadOfflineName(thread: BuildThread): string | undefined;
  isChildrenOpen(node: BuildSidebarThreadNode): boolean;
  onToggleChildren(node: BuildSidebarThreadNode): void;
  onOpenThread(thread: BuildThread): void;
  onOpenChildNode(repo: LocalRepositoryEntry, node: BuildSidebarThreadNode): void;
  onSplitThread(thread: BuildThread, place: OpenPlace): void;
  onRenameThread(thread: BuildThread): void;
  onDeleteThread(thread: BuildThread): void;
}) {
  const sideChats = useSideQuestionStore((state) => state.byConversation);
  const pinnedIds = threads.map((thread) => thread.id);
  const movePin = (id: string, target: string, after: boolean) =>
    reorderPinnedBuildThreads(scope, reorderIds(pinnedIds, [id], target, after));
  const reorderPins = usePointerReorder({
    scope: "build-pinned",
    axis: "y",
    // A pinned chat moves in its list, and splits the page when it is dropped there.
    getDrag: (id) => {
      const thread = threads.find((item) => item.id === id);
      return thread
        ? { id, label: thread.title, carries: { "workspace-place": buildThreadPath(id) } }
        : null;
    },
    onDrop: (drag, target, after) => movePin(drag.id, target, after),
    onKeyboardMove: (id, direction) => {
      const target = pinnedIds[pinnedIds.indexOf(id) + direction];
      if (target) movePin(id, target, direction === 1);
    },
  });
  return (
    <section aria-label="Pinned threads" className="flex flex-col pb-1.5">
      <NavGroupHeading name="Pinned" className="px-(--ui-row-inset) opacity-70" />
      <div {...reorderPins}>
        {threads.map((thread) => {
          const node = nodes.get(thread.id);
          const repo = repos.find((item) => item.id === thread.folderId);
          const folderName = repo?.name ?? thread.folderName;
          const hasChildren = Boolean(node?.children.length);
          const childrenOpen = Boolean(node && hasChildren && isChildrenOpen(node));
          return (
            <Fragment key={thread.id}>
              <div data-reorder-item={thread.id}>
                <BuildThreadRow
                  scope={scope}
                  thread={thread}
                  status={statusByThread[thread.id] ?? "idle"}
                  active={thread.id === activeThreadId}
                  level={0}
                  subtitle={folderName}
                  stateLine
                  hostOffline={isThreadOffline(thread)}
                  hostOfflineName={threadOfflineName(thread)}
                  hasChildren={hasChildren}
                  childrenOpen={childrenOpen}
                  collapsedStatus={node?.subtreeStatus}
                  onToggleChildren={node ? () => onToggleChildren(node) : undefined}
                  onSelect={() => onOpenThread(thread)}
                  onSplit={(place) => onSplitThread(thread, place)}
                  onRename={() => onRenameThread(thread)}
                  onArchive={() => archiveChats(scope, [thread])}
                  onDelete={() => onDeleteThread(thread)}
                />
              </div>
              {(node && childrenOpen) || sideChats[thread.id]?.open ? (
                <BuildThreadTreeBranch
                  scope={scope}
                  nodes={node && childrenOpen ? node.children : []}
                  lead={
                    sideChats[thread.id]?.open ? (
                      <BuildSideChatItem
                        key={`side:${thread.id}`}
                        conversationId={thread.id}
                        level={1}
                        active={false}
                        onSelect={() => onOpenThread(thread)}
                      />
                    ) : undefined
                  }
                  level={1}
                  activeThreadId={activeThreadId}
                  isThreadOffline={isThreadOffline}
                  threadOfflineName={threadOfflineName}
                  isChildrenOpen={isChildrenOpen}
                  onToggleChildren={onToggleChildren}
                  onOpenThread={onOpenThread}
                  onOpenChildNode={repo ? (child) => onOpenChildNode(repo, child) : undefined}
                  onSplitThread={onSplitThread}
                  onRenameThread={onRenameThread}
                  onArchiveThread={(item) => archiveChats(scope, [item])}
                  onDeleteThread={onDeleteThread}
                />
              ) : null}
            </Fragment>
          );
        })}
      </div>
    </section>
  );
}
