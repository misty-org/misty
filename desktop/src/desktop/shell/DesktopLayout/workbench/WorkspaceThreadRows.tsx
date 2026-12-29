import { Archive, GitBranch, MessageSquare, Pencil, Plus, Trash2 } from "lucide-react";
import {
  MenuItem,
  MenuSeparator,
  notify,
  type ResourceSession,
  type WorkbenchRow,
} from "@misty/ui";
import { openWorkPage } from "@/desktop/shell/DesktopLayout/space_navigation";
import type { WorkspaceView } from "@/features/app-windows";
import {
  classifySessionStatus,
  dropServerConversation,
  runsAgent,
  useServerConversations,
  useSessionRegistry,
  type AgentSession,
  type UnifiedSessionStatus,
} from "@/features/sessions";
import { errorText } from "@/shared/lib/format";
import {
  useWorkspaceThreadsStore,
  type WorkspaceThread,
} from "@/features/sessions/workspace_threads_store";
import { workspacePath } from "./workspaces/catalog";
import { openListedChat, openListedTerminal } from "./open_listed_agent";
import { forgetSavedConversation } from "./workspaces/session_saving";
import type { WorkspaceCardInfo } from "./workspaces/workspace_cards";
import { engineIcon } from "./workspaces/WorkspaceEngineIcon";

export interface ThreadActionCallbacks {
  onNewThread(workspaceId: string, workspaceName: string, isGit: boolean): void;
  onRenameThread(
    workspaceId: string,
    workspaceName: string,
    isGit: boolean,
    thread: WorkspaceThread,
  ): void;
  onConfirmDelete(input: {
    title: string;
    what: string;
    confirmLabel?: string;
    onConfirm: () => Promise<void> | void;
  }): void;
}

/** Renames, archives or deletes a conversation here and on the owner's other devices. */
async function changeEverywhere(
  session: AgentSession,
  change: "rename" | "archive" | "delete",
  title = "",
) {
  const { sessionId, account } = session;
  const threads = useWorkspaceThreadsStore.getState();
  const registry = useSessionRegistry.getState();
  const here = Boolean(registry.sessionsById[sessionId]);
  try {
    if (change !== "delete" && useServerConversations.getState().byId[sessionId]) {
      if (change === "rename") await threads.renameConversation(sessionId, title);
      else await threads.archiveConversation(sessionId);
    }
    if (change === "delete") {
      // A conversation that ran here is remembered as deleted, so the server hears it once it can be reached.
      if (here) await forgetSavedConversation(account, sessionId);
      if (useServerConversations.getState().byId[sessionId])
        await threads.deleteConversation(sessionId).catch((error: unknown) => {
          if (!here) throw error;
        });
      dropServerConversation(sessionId);
    }
    if (here)
      registry.upsertSession(
        change === "rename" ? { ...session, agentName: title } : { ...session, archived: true },
      );
  } catch (error) {
    notify({ tone: "error", message: errorText(error) });
  }
}

const statusDots = { needs_you: "waiting", working: "running", idle: undefined } as const;
const statusWords = { needs_you: "needs you", working: "working", idle: undefined } as const;

/** What a chat and an agent in a terminal show the same way. */
const agentRow = (title: string, provider: string, status: UnifiedSessionStatus) => ({
  depth: 2 as const,
  title,
  detail: statusWords[status] as string | undefined,
  icon: engineIcon(provider),
  statusDot: statusDots[status],
});

/**
 * Builds `Thread` (`depth: 1`) and `Conversation` (`depth: 2`) sidebar rows for a Workspace.
 * Clicking a conversation opens its tab in the parent Thread.
 * Archive and Delete always go through confirmation dialogs.
 */
export function buildWorkspaceThreadRows({
  scope,
  workspaceId,
  workspaceName,
  isGit,
  threads,
  activeThreadId,
  sessions,
  card,
  threadBySession,
  elsewhere,
  onOpen,
  callbacks,
}: {
  scope: string;
  workspaceId: string;
  workspaceName: string;
  isGit: boolean;
  threads: readonly WorkspaceThread[];
  activeThreadId: string;
  sessions: readonly AgentSession[];
  /** What runs in the workspace now. */
  card: Pick<WorkspaceCardInfo, "sessions" | "reveal"> | undefined;
  threadBySession: Readonly<Record<string, string>>;
  /** The conversations another computer runs, with that computer's name. */
  elsewhere: ReadonlyMap<string, string>;
  onOpen: (view: WorkspaceView) => void;
  callbacks: ThreadActionCallbacks;
}): WorkbenchRow[] {
  const rows: WorkbenchRow[] = [];
  const defaultThread = threads.find((t) => t.isDefault) ?? threads[0];
  const place = { scope, workspaceId, onOpen };
  // An agent that works in a terminal without a chat is here for as long as it works there.
  const held = new Set(sessions.flatMap((s) => s.bindings.map((b) => b.ptyId)));
  const inTerminals = (card?.sessions ?? []).filter(
    (item) => runsAgent(item) && !held.has(item.id),
  );

  for (const thread of threads) {
    if (thread.archivedAt) continue;
    const threadSessions = sessions.filter((s) => {
      if (s.archived || s.workspaceId !== workspaceId) return false;
      const mapped = threadBySession[s.sessionId];
      if (mapped) return mapped === thread.id;
      return defaultThread ? thread.id === defaultThread.id : false;
    });

    const terminals: ResourceSession[] = thread.id === defaultThread?.id ? inTerminals : [];
    const statuses = [
      ...threadSessions.map((s) => s.status),
      ...terminals.map((item) => classifySessionStatus(item.state)),
    ];
    const running = statuses.includes("working");
    const waiting = statuses.includes("needs_you");

    rows.push({
      id: `thread:${workspaceId}:${thread.id}`,
      depth: 1,
      title: thread.name,
      detail: thread.gitBranch ? thread.gitBranch : thread.isDefault ? "default" : undefined,
      icon: thread.gitBranch ? <GitBranch /> : <MessageSquare />,
      current: thread.id === activeThreadId,
      statusDot: waiting ? "waiting" : running ? "running" : undefined,
      count: statuses.length,
      onOpen: () => {
        useWorkspaceThreadsStore.getState().setActiveThread(workspaceId, thread.id);
        openWorkPage(workspacePath(null, workspaceId), onOpen);
      },
      actions: () => (
        <>
          <MenuItem
            icon={Plus}
            label="New thread"
            onSelect={() => callbacks.onNewThread(workspaceId, workspaceName, isGit)}
          />
          <MenuItem
            icon={Pencil}
            label="Rename thread"
            onSelect={() => callbacks.onRenameThread(workspaceId, workspaceName, isGit, thread)}
          />
          <MenuSeparator />
          <MenuItem
            icon={Archive}
            label="Archive thread"
            onSelect={() =>
              callbacks.onConfirmDelete({
                title: `Archive "${thread.name}"?`,
                what: "This hides the thread and its conversations from the sidebar. You can restore it later from the server.",
                confirmLabel: "Archive",
                onConfirm: async () => {
                  await useWorkspaceThreadsStore.getState().archiveThread(workspaceId, thread.id);
                },
              })
            }
          />
          <MenuItem
            icon={Trash2}
            label="Delete thread"
            onSelect={() =>
              callbacks.onConfirmDelete({
                title: `Delete "${thread.name}"?`,
                what: "This permanently removes the thread from this workspace. Sessions stay unassigned or can be deleted individually.",
                confirmLabel: "Delete",
                onConfirm: async () => {
                  await useWorkspaceThreadsStore.getState().deleteThread(workspaceId, thread.id);
                },
              })
            }
          />
        </>
      ),
    });

    for (const sess of threadSessions) {
      const target =
        sess.bindings.find((b) => b.alive)?.ptyId || sess.bindings[0]?.ptyId || sess.sessionId;
      const row = agentRow(
        sess.agentName || sess.provider || "Conversation",
        sess.provider,
        sess.status,
      );
      rows.push({
        ...row,
        id: `conv:${workspaceId}:${thread.id}:${sess.sessionId}`,
        detail: row.detail ?? elsewhere.get(sess.sessionId),
        onOpen: () => {
          const store = useWorkspaceThreadsStore.getState();
          store.setActiveThread(workspaceId, thread.id);
          store.openTab(thread.id, target);
          openListedChat(
            { target, title: sess.agentName || sess.provider || "Agent", provider: sess.provider },
            place,
          );
        },
        actions: () => (
          <>
            <MenuItem
              icon={Pencil}
              label="Rename conversation"
              onSelect={() => {
                const next = window.prompt(
                  "Conversation title",
                  sess.agentName || sess.provider || "",
                );
                if (!next || !next.trim()) return;
                void changeEverywhere(sess, "rename", next.trim());
              }}
            />
            <MenuSeparator />
            <MenuItem
              icon={Archive}
              label="Archive conversation"
              onSelect={() =>
                callbacks.onConfirmDelete({
                  title: `Archive "${sess.agentName || sess.provider || "conversation"}"?`,
                  what: "This archives the conversation and removes it from this thread's open tabs.",
                  confirmLabel: "Archive",
                  onConfirm: async () => {
                    await changeEverywhere(sess, "archive");
                  },
                })
              }
            />
            <MenuItem
              icon={Trash2}
              label="Delete conversation"
              onSelect={() =>
                callbacks.onConfirmDelete({
                  title: `Delete "${sess.agentName || sess.provider || "conversation"}"?`,
                  what: "This permanently deletes the conversation on all your devices.",
                  confirmLabel: "Delete",
                  onConfirm: async () => {
                    await changeEverywhere(sess, "delete");
                  },
                })
              }
            />
          </>
        ),
      });
    }

    for (const terminal of terminals)
      rows.push({
        ...agentRow(
          terminal.label || terminal.agent || "Agent",
          terminal.agent ?? "",
          classifySessionStatus(terminal.state),
        ),
        id: `terminal:${workspaceId}:${terminal.id}`,
        onOpen: () => void openListedTerminal(terminal, card, place),
      });
  }

  return rows;
}
