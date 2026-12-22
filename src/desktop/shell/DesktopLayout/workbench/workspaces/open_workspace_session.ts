import type { ResourceSession } from "@misty/ui";
import { useSidePanel } from "@/features/agents";
import { getWorkspaceCatalog, workspacePath } from "./catalog";
import { isWorkspaceAgentSession, sessionIds, sessionKey } from "./workspace_sessions";
import { showWorkspaceSession } from "./workspace_session_view";
import { showWorkspaceShell } from "./workspace_terminals";

// A resource label or folder is not a workspace identity. Only reopen sessions
// that are still bound to a workspace in this window's scoped inventory.
export function workspaceForSession(scope: string, target: string) {
  return getWorkspaceCatalog(scope).items.find(
    (entry) => !entry.archived && sessionIds(sessionKey(scope, entry.id)).includes(target),
  )?.id;
}

export function openWorkspaceSession(scope: string, workspace: string, session: ResourceSession) {
  if (isWorkspaceAgentSession(session)) {
    showWorkspaceSession(scope, workspace, {
      kind: "agent",
      title: session.label || session.agent || "Agent",
      provider: session.agent || undefined,
      target: session.id,
      mode: "chat",
    });
  } else {
    showWorkspaceShell(scope, workspace, {
      id: session.id,
      title: session.label || "Terminal",
      folder: session.folder,
    });
    useSidePanel.getState().open("terminal");
  }
}

export function sessionDestination(scope: string, session: ResourceSession) {
  const workspace = workspaceForSession(scope, session.id);
  if (!workspace) return;
  openWorkspaceSession(scope, workspace, session);
  return workspacePath(null, workspace);
}
