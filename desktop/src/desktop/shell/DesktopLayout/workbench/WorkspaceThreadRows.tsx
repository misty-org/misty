import { Archive, GitBranch, MessageSquare, Pencil, Plus, Trash2 } from "lucide-react";
import { MenuItem, MenuSeparator, notify, type WorkbenchRow } from "@misty/ui";
import { openWorkPage } from "@/desktop/shell/DesktopLayout/space_navigation";
import type { WorkspaceView } from "@/features/app-windows";
import {
  dropServerConversation,
  useServerConversations,
  useSessionRegistry,
  type AgentSession,
} from "@/features/sessions";
import { errorText } from "@/shared/lib/format";
import {
  useWorkspaceThreadsStore,
  type WorkspaceThread,
} from "@/features/sessions/workspace_threads_store";
import { workspacePath } from "./workspaces/catalog";
import { forgetSavedConversation } from "./workspaces/session_saving";
import { showWorkspaceSession } from "./workspaces/workspace_session_view";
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
  threadBySession: Readonly<Record<string, string>>;
  /** The conversations another computer runs, with that computer's name. */
  elsewhere: ReadonlyMap<string, string>;
  onOpen: (view: WorkspaceView) => void;
  callbacks: ThreadActionCallbacks;
}): WorkbenchRow[] {
  const rows: WorkbenchRow[] = [];
  const defaultThread = threads.find((t) => t.isDefault) ?? threads[0];

  for (const thread of threads) {
    if (thread.archivedAt) continue;
    const threadSessions = sessions.filter((s) => {
      if (s.archived || s.workspaceId !== workspaceId) return false;
      const mapped = threadBySession[s.sessionId];
      if (mapped) return mapped === thread.id;
      return defaultThread ? thread.id === defaultThread.id : false;
    });

    const running = threadSessions.some((s) => s.status === "working");
    const waiting = threadSessions.some((s) => s.status === "needs_you");

    rows.push({
      id: `thread:${workspaceId}:${thread.id}`,
      depth: 1,
      title: thread.name,
      detail: thread.gitBranch ? thread.gitBranch : thread.isDefault ? "default" : undefined,
      icon: thread.gitBranch ? <GitBranch /> : <MessageSquare />,
      current: thread.id === activeThreadId,
      statusDot: waiting ? "waiting" : running ? "running" : undefined,
      count: threadSessions.length,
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
      const runtimeTarget =
        sess.bindings.find((b) => b.alive)?.ptyId || sess.bindings[0]?.ptyId || sess.sessionId;
      rows.push({
        id: `conv:${workspaceId}:${thread.id}:${sess.sessionId}`,
        depth: 2,
        title: sess.agentName || sess.provider || "Conversation",
        detail:
          sess.status === "needs_you"
            ? "needs you"
            : sess.status === "working"
              ? "working"
              : elsewhere.get(sess.sessionId),
        icon: engineIcon(sess.provider),
        statusDot:
          sess.status === "needs_you"
            ? "waiting"
            : sess.status === "working"
              ? "running"
              : undefined,
        onOpen: () => {
          const store = useWorkspaceThreadsStore.getState();
          store.setActiveThread(workspaceId, thread.id);
          store.openTab(thread.id, runtimeTarget);
          showWorkspaceSession(scope, workspaceId, {
            kind: "agent",
            mode: "chat",
            target: runtimeTarget,
            title: sess.agentName || sess.provider || "Agent",
            provider: sess.provider,
          });
          openWorkPage(workspacePath(null, workspaceId), onOpen);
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
  }

  return rows;
}
