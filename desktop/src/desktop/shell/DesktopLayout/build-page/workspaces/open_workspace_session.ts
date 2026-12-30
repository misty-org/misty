import type { ResourceSession } from "@misty/ui";
import { useSidePanel } from "@/features/agents";
import { openTool } from "@/features/agents/tool_host";
import {
  buildThreadPath,
  getBuildThread,
  getBuildThreadsState,
} from "@/desktop/shell/DesktopLayout/build-page/build_threads";
import { getWorkspaceCatalog } from "./catalog";
import { isTerminalFreeChat, sessionIds, sessionKey } from "./workspace_sessions";
import { hasWorkspaceShell, showWorkspaceShell } from "./workspace_terminals";
import { workspaceThread } from "./workspace_thread";

/** Shows a running session in the Build thread it belongs to, and hands back where that is. */
export function sessionDestination(scope: string, session: ResourceSession) {
  const chat = isTerminalFreeChat(session.id);
  // A resource label or folder is not an identity. Only a session still bound here is reopened.
  const holds = (entry: { id: string; archived?: boolean }) =>
    !entry.archived &&
    (sessionIds(sessionKey(scope, entry.id)).includes(session.id) ||
      hasWorkspaceShell(scope, entry.id, session.id));
  let thread = getBuildThread(scope, session.id) ?? getBuildThreadsState(scope).threads.find(holds);
  if (!thread) {
    const workspace = getWorkspaceCatalog(scope).items.find(holds);
    thread =
      workspace &&
      workspaceThread(
        scope,
        workspace.id,
        chat
          ? { id: session.id, title: session.label, engine: session.agent ?? undefined }
          : undefined,
      );
  }
  if (!thread) return;
  if (!chat && thread.id !== session.id) {
    showWorkspaceShell(scope, thread.id, {
      id: session.id,
      title: session.label || "Terminal",
      folder: session.folder,
    });
    useSidePanel.getState().open("terminal");
    openTool("terminal");
  }
  return buildThreadPath(thread.id);
}
