import { useServerConversations } from "@/features/sessions";
import { workspacePath } from "@/desktop/shell/DesktopLayout/workbench/workspaces/catalog";
import { currentWorkScope } from "@/desktop/shell/DesktopLayout/workbench/workspaces/work_draft";
import { showWorkspaceSession } from "@/desktop/shell/DesktopLayout/workbench/workspaces/workspace_session_view";

/** Puts an agent's chat in front of its workspace in Work, and hands back where that is. */
export function showAgentChat(chat: {
  workspaceId: string;
  sessionId: string;
  title: string;
  engine: string;
}): string {
  showWorkspaceSession(currentWorkScope(), chat.workspaceId, {
    target: chat.sessionId,
    title: chat.title || "Agent",
    provider: chat.engine || undefined,
  });
  return workspacePath(null, chat.workspaceId);
}

/** The same for a chat only its id is known of. */
export function showChatOf(sessionId: string): string | undefined {
  const row = useServerConversations.getState().byId[sessionId];
  if (!row?.workspace_id) return undefined;
  return showAgentChat({
    workspaceId: row.workspace_id,
    sessionId,
    title: row.title,
    engine: row.engine_id,
  });
}
