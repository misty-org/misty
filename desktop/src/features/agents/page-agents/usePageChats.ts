import { useMemo } from "react";
import { useSessionRegistry, type AgentSession } from "@features/agents/sessions";

/** The chats kept under a page, or under Buddy, the newest first. */
export function usePageChats(workspaceId: string): AgentSession[] {
  const sessions = useSessionRegistry((state) => state.sessionsById);
  return useMemo(
    () =>
      Object.values(sessions)
        .filter((chat) => chat.workspaceId === workspaceId && !chat.archived)
        .sort((a, b) => b.lastActivityAt - a.lastActivityAt),
    [sessions, workspaceId],
  );
}
