import { type ChatAgent, chatAgentStatus } from "@features/agents/transcript";
import { classifySessionStatus, type UnifiedSessionStatus } from "@features/agents/sessions";
import {
  buildConversationTree,
  parentConversationIdOf,
  type ServerConversation,
} from "@misty/agent-kit/conversation/conversationsApi";
import type { BuildThread } from "./buildThreads";

export type BuildSidebarNodeKind = "thread" | "server_child" | "live_agent";

export interface BuildSidebarThreadNode {
  id: string;
  kind: BuildSidebarNodeKind;
  title: string;
  engine?: string;
  status: UnifiedSessionStatus;
  /** Most pressing status across this node and all of its descendants. */
  subtreeStatus: UnifiedSessionStatus;
  /** Total number of descendants under this node. */
  descendantCount: number;
  thread?: BuildThread;
  serverConversation?: ServerConversation;
  liveAgent?: ChatAgent;
  parentId?: string;
  rootThread?: BuildThread;
  depth: number;
  children: BuildSidebarThreadNode[];
}

function morePressingStatus(
  a: UnifiedSessionStatus,
  b: UnifiedSessionStatus,
): UnifiedSessionStatus {
  if (a === "needs_you" || b === "needs_you") return "needs_you";
  if (a === "working" || b === "working") return "working";
  return "idle";
}

interface RawTreeEntry {
  id: string;
  kind: "thread" | "server_child";
  title: string;
  engine?: string;
  status: UnifiedSessionStatus;
  parentId?: string;
  thread?: BuildThread;
  serverConversation?: ServerConversation;
  rootThread?: BuildThread;
}

/**
 * Organizes a folder's Build threads, server-synced child conversations (`started_by`),
 * and live host-tracked child agents (`chat_agents`) into a multi-level tree of who started whom.
 */
export function buildFolderThreadTree(params: {
  folderThreads: readonly BuildThread[];
  allFolderThreads?: readonly BuildThread[];
  statusByThread: Readonly<Record<string, UnifiedSessionStatus>>;
  serverConversations?: Readonly<Record<string, ServerConversation>> | null;
  liveAgentsByParent?: Readonly<Record<string, readonly ChatAgent[]>>;
}): BuildSidebarThreadNode[] {
  const {
    folderThreads,
    allFolderThreads = folderThreads,
    statusByThread,
    serverConversations,
    liveAgentsByParent,
  } = params;

  const threadById = new Map<string, BuildThread>();
  for (const thread of allFolderThreads) threadById.set(thread.id, thread);

  const entries: RawTreeEntry[] = [];
  const entryById = new Map<string, RawTreeEntry>();

  for (const thread of folderThreads) {
    const serverRow = serverConversations?.[thread.id];
    const parentId =
      thread.parentThreadId ??
      thread.startedBy?.conversationId ??
      parentConversationIdOf(serverRow);
    const entry: RawTreeEntry = {
      id: thread.id,
      kind: "thread",
      title: thread.title,
      engine: thread.engine ?? serverRow?.engine_id,
      status: statusByThread[thread.id] ?? "idle",
      parentId,
      thread,
      serverConversation: serverRow,
      rootThread: thread,
    };
    entries.push(entry);
    entryById.set(entry.id, entry);
  }

  // Pull in non-archived server conversations whose `started_by` chain leads into this folder's threads.
  if (serverConversations) {
    const candidates = Object.values(serverConversations)
      .filter((row) => !row.archived_at && !entryById.has(row.id) && parentConversationIdOf(row))
      .sort(
        (a, b) => (Date.parse(b.updated_at || "") || 0) - (Date.parse(a.updated_at || "") || 0),
      );
    let added = true;
    while (added) {
      added = false;
      for (const row of candidates) {
        if (entryById.has(row.id)) continue;
        const parentId = parentConversationIdOf(row);
        if (!parentId) continue;
        const parentEntry = entryById.get(parentId);
        const archivedParent = threadById.get(parentId);
        if (!parentEntry && !archivedParent) continue;
        const entry: RawTreeEntry = {
          id: row.id,
          kind: "server_child",
          title: row.title || row.engine_id || "Agent",
          engine: row.engine_id,
          status: statusByThread[row.id] ?? classifySessionStatus(row.status),
          parentId,
          serverConversation: row,
          rootThread: parentEntry?.rootThread ?? archivedParent,
        };
        entries.push(entry);
        entryById.set(entry.id, entry);
        added = true;
      }
    }
  }

  const resolveMissingParent = (missingId: string): string | undefined => {
    const archivedThread = threadById.get(missingId);
    if (archivedThread) {
      return (
        archivedThread.parentThreadId ??
        archivedThread.startedBy?.conversationId ??
        parentConversationIdOf(serverConversations?.[missingId])
      );
    }
    return parentConversationIdOf(serverConversations?.[missingId]);
  };

  const baseTree = buildConversationTree(
    entries,
    (entry) => entry.id,
    (entry) => entry.parentId,
    resolveMissingParent,
  );

  const materialize = (
    node: ReturnType<typeof buildConversationTree<RawTreeEntry>>[number],
    inheritedRoot?: BuildThread,
  ): BuildSidebarThreadNode => {
    const rootThread = node.item.rootThread ?? node.item.thread ?? inheritedRoot;
    const children = node.children.map((child) => materialize(child, rootThread));

    // Merge live host-tracked child agents (`chat_agents`) without duplicating existing child threads.
    const liveAgents = liveAgentsByParent?.[node.id] ?? [];
    for (const agent of liveAgents) {
      const liveStatus = chatAgentStatus(agent.state);
      const matched = children.find(
        (child) =>
          child.id === agent.id ||
          child.thread?.startedBy?.runId === agent.id ||
          child.serverConversation?.active_run_id === agent.id ||
          (child.serverConversation?.started_by?.run_id === agent.id &&
            (!agent.title || child.title === agent.title)),
      );
      if (matched) {
        matched.status = morePressingStatus(matched.status, liveStatus);
        matched.subtreeStatus = morePressingStatus(matched.subtreeStatus, liveStatus);
        continue;
      }
      children.push({
        id: agent.id,
        kind: "live_agent",
        title: agent.title?.trim() || "Agent",
        status: liveStatus,
        subtreeStatus: liveStatus,
        descendantCount: 0,
        liveAgent: agent,
        parentId: node.id,
        rootThread,
        depth: node.depth + 1,
        children: [],
      });
    }

    let subtreeStatus: UnifiedSessionStatus = node.item.status;
    let descendantCount = 0;
    for (const child of children) {
      subtreeStatus = morePressingStatus(subtreeStatus, child.subtreeStatus);
      descendantCount += 1 + child.descendantCount;
    }

    return {
      id: node.id,
      kind: node.item.kind,
      title: node.item.title,
      engine: node.item.engine,
      status: node.item.status,
      subtreeStatus,
      descendantCount,
      thread: node.item.thread,
      serverConversation: node.item.serverConversation,
      parentId: node.parentId,
      rootThread,
      depth: node.depth,
      children,
    };
  };

  return baseTree.map((root) => materialize(root));
}

/**
 * Takes the pinned threads out of a folder's tree, each with the agents it started, so a thread
 * shows in one place only. A pinned thread inside another pinned one stands on its own too.
 */
export function splitPinnedThreads(nodes: readonly BuildSidebarThreadNode[]): {
  pinned: BuildSidebarThreadNode[];
  rest: BuildSidebarThreadNode[];
} {
  const pinned: BuildSidebarThreadNode[] = [];
  const rest: BuildSidebarThreadNode[] = [];
  for (const node of nodes) {
    const inside = splitPinnedThreads(node.children);
    let kept = node;
    if (inside.pinned.length) {
      kept = { ...node, children: inside.rest, subtreeStatus: node.status, descendantCount: 0 };
      for (const child of inside.rest) {
        kept.subtreeStatus = morePressingStatus(kept.subtreeStatus, child.subtreeStatus);
        kept.descendantCount += 1 + child.descendantCount;
      }
    }
    (node.thread?.pinned ? pinned : rest).push(kept);
    pinned.push(...inside.pinned);
  }
  return { pinned, rest };
}
