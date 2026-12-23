import { useSessionRegistry } from "@/features/sessions";
import { useConversationDevice } from "./conversations_elsewhere";
import { workspaceChatId } from "./workspace_agent_profile";

/** Which conversation a workspace shows: its running session's, or its new chat's. */
export function useWorkspaceConversation(
  workspaceId: string,
  target: string | undefined,
  viewerUserId: string,
) {
  const registrySession = useSessionRegistry((s) =>
    target ? s.findByRuntimeId(target) : undefined,
  );
  const elsewhere = useConversationDevice(viewerUserId, target ?? "");
  const chat = workspaceChatId(workspaceId);
  const fallbackConversationId = target ? `${chat}:${target}` : chat;
  const effectiveConversationId =
    target && elsewhere ? target : (registrySession?.sessionId ?? fallbackConversationId);
  return { registrySession, elsewhere, fallbackConversationId, effectiveConversationId };
}
