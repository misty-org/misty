import type { TerminalAgentId } from "@/features/agents";
import { useServerConversations } from "@/features/sessions";
import {
  buildThreadPath,
  createBuildThread,
  ensureChildBuildThread,
  getBuildThread,
  getBuildThreadsState,
  updateBuildThread,
  type BuildThread,
} from "@/desktop/shell/DesktopLayout/build-page/buildThreads";
import {
  addLocalRepository,
  getLocalRepositories,
  normalizeRepositoryPath,
} from "@/desktop/shell/DesktopLayout/build-page/repositoryRegistry";
import { getWorkspaceCatalog } from "./catalog";
import { getWorkspaceFolders } from "./workspaceFolder";
import { currentWorkspaceSession } from "./workspaceSessionViewHelpers";
import { isTerminalFreeChat, sessionIds, sessionKey } from "./workspaceSessions";

interface WorkspaceChat {
  id: string;
  title?: string;
  engine?: string;
}

function lastChat(scope: string, workspaceId: string): WorkspaceChat | undefined {
  const shown = currentWorkspaceSession(scope, workspaceId);
  if (shown) return { id: shown.target, title: shown.title, engine: shown.provider };
  const [row] = Object.values(useServerConversations.getState().byId)
    .filter((item) => item.workspace_id === workspaceId && !item.archived_at)
    .sort((a, b) => b.updated_at.localeCompare(a.updated_at));
  if (row) return { id: row.id, title: row.title, engine: row.engine_id };
  const id = sessionIds(sessionKey(scope, workspaceId)).find(isTerminalFreeChat);
  return id ? { id } : undefined;
}

/**
 * The Build thread for a workspace's chat, or for its last one. A workspace, such as one the phone made, isn't a page
 * of its own, so its chat goes on as a thread of its folder. There is none when it has no folder here.
 */
export function workspaceThread(
  scope: string,
  workspaceId: string,
  asked?: WorkspaceChat,
): BuildThread | undefined {
  const parent = getBuildThread(scope, workspaceId);
  if (parent && !asked) return parent;
  const chat = asked ?? lastChat(scope, workspaceId);
  const known = chat && getBuildThread(scope, chat.id);
  if (known) return known;
  // An agent another chat started works in that chat's checkout.
  if (parent && chat)
    return ensureChildBuildThread(scope, {
      id: chat.id,
      folderId: parent.folderId,
      folderPath: parent.folderPath,
      checkoutPath: parent.checkoutPath,
      worktreeMode: parent.worktreeMode,
      worktreeBranch: parent.worktreeBranch,
      title: chat.title,
      engine: (chat.engine || undefined) as TerminalAgentId | undefined,
      parentThreadId: parent.id,
    });
  // Lists of what is on the disk also hold Build's own folders.
  const linked =
    getWorkspaceFolders(scope)?.[workspaceId] ??
    getLocalRepositories(scope).find((item) => item.id === workspaceId)?.path;
  const path = linked && normalizeRepositoryPath(linked);
  if (!path) return undefined;
  const entry = getWorkspaceCatalog(scope).items.find((item) => item.id === workspaceId);
  const open = chat
    ? undefined
    : getBuildThreadsState(scope).threads.find(
        (thread) => !thread.archived && normalizeRepositoryPath(thread.checkoutPath) === path,
      );
  if (open) return open;
  // A worktree Misty made belongs to the folder it was made from.
  const main = path.replace(/[\\/]\.worktrees[\\/][^\\/]+$/, "");
  const folder =
    getLocalRepositories(scope).find((item) => item.path === main) ??
    addLocalRepository(scope, { path: main, spaceId: null });
  if (!folder) return undefined;
  const place = { folderId: folder.id, folderPath: folder.path, checkoutPath: path };
  const thread = chat
    ? ensureChildBuildThread(scope, {
        ...place,
        id: chat.id,
        worktreeMode: path === main ? "local" : "worktree",
        title: chat.title || entry?.name,
        engine: (chat.engine || undefined) as TerminalAgentId | undefined,
      })
    : createBuildThread(scope, {
        ...place,
        worktreeMode: path === main ? "local" : "existing_worktree",
        title: entry?.name,
      });
  const task =
    entry?.taskId && entry.projectId ? { id: entry.taskId, teamId: entry.projectId } : undefined;
  if (!task && !entry?.trackerRef) return thread;
  const links = {
    ...(task && { task }),
    ...(entry?.trackerRef && { trackerRef: entry.trackerRef }),
  };
  updateBuildThread(scope, thread.id, links, false);
  return { ...thread, ...links };
}

export function workspaceThreadPath(scope: string, workspaceId: string, chat?: WorkspaceChat) {
  const thread = workspaceThread(scope, workspaceId, chat);
  return thread && buildThreadPath(thread.id);
}
