import { useServerConversations } from "@/features/sessions";
import type { TerminalAgentId } from "@/features/agents";
import {
  buildThreadPath,
  updateBuildThread,
} from "@/desktop/shell/DesktopLayout/build-page/build_threads";
import { currentWorkScope } from "@/desktop/shell/DesktopLayout/build-page/workspaces/work_draft";
import { workspaceThread } from "@/desktop/shell/DesktopLayout/build-page/workspaces/workspace_thread";

interface AgentChat {
  workspaceId: string;
  sessionId: string;
  title: string;
  engine: string;
}

function chatRoute(chat: AgentChat): string | undefined {
  const scope = currentWorkScope();
  const thread = workspaceThread(scope, chat.workspaceId, {
    id: chat.sessionId,
    title: chat.title,
    engine: chat.engine,
  });
  if (!thread) return undefined;
  if (chat.engine && thread.engine !== chat.engine)
    updateBuildThread(scope, thread.id, { engine: chat.engine as TerminalAgentId }, false);
  return buildThreadPath(thread.id);
}

/** Where an agent's chat is: a thread in Build. */
export const showAgentChat = (chat: AgentChat): string =>
  chatRoute(chat) ?? buildThreadPath(chat.sessionId);

/** The same for a chat only its id is known of, when it can be opened here. */
export function showChatOf(sessionId: string): string | undefined {
  const row = useServerConversations.getState().byId[sessionId];
  if (!row?.workspace_id) return undefined;
  return chatRoute({
    workspaceId: row.workspace_id,
    sessionId,
    title: row.title,
    engine: row.engine_id,
  });
}
