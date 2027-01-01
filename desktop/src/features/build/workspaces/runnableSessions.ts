import { listConversations } from "@misty/agent-kit/conversation/conversationsApi";
import { Refused } from "@misty/agent-kit/host/refused";
import { apiRequest } from "@api/client/request";
import {
  serverSession,
  useSessionRegistry,
  type AgentSession,
  type ConversationDetails,
} from "@features/agents/sessions";
import {
  agentsPageName,
  agentsPageOf,
  isBuddyWorkspace,
} from "@features/agents/page-agents/pageWorkspace";
import { openWorkspace } from "./openWorkspace";
import type { RunnableSession } from "./runPrompt";
import { workspaceAgentId } from "./workspaceAgentProfile";
import { useWorkspaceStructuredSessionStore } from "./workspaceStructuredSessionStore";

/** Whose conversations this window runs, and as which computer. */
export interface Owner {
  account: string;
  deviceId: string;
  scope: string;
}

export const sessionOf = (id: string) => useWorkspaceStructuredSessionStore.getState().sessions[id];
export const working = (id: string) => Boolean(sessionOf(id)?.activeRunId);

/** The conversation as this computer knows it. Ordinary chats can continue on any of the owner's computers. */
async function registrySession({ account }: Owner, id: string): Promise<AgentSession> {
  const known = useSessionRegistry.getState().sessionsById[id];
  if (known) return known;
  const row = (await listConversations(apiRequest)).find((item) => item.id === id);
  if (!row) throw new Refused("This conversation is no longer available.");
  return useSessionRegistry
    .getState()
    .upsertSession({ ...serverSession(account, row), activeDeviceId: "local" });
}

/** A conversation with all it needs to run a turn here without its page being open. */
export async function runnable(owner: Owner, id: string): Promise<RunnableSession> {
  const { account, scope } = owner;
  const session = await registrySession(owner, id);
  const { workspaceId } = session;
  // A server that can't be reached now isn't a refusal, so the message waits for it.
  const page = agentsPageOf(workspaceId);
  const { name, folder } = isBuddyWorkspace(workspaceId)
    ? { name: "Buddy", folder: undefined }
    : page
      ? { name: agentsPageName[page], folder: undefined }
      : await openWorkspace(scope, account, workspaceId);
  return {
    conversationId: id,
    workspaceId,
    title: name,
    folder,
    spaceId: session.linkedSpaceId || undefined,
    account,
    agentId: workspaceAgentId(workspaceId),
    engine: session.provider,
    registrySessionId: id,
  };
}

/** What is saved about a conversation next to its turns. */
export const detailsOf = (session: RunnableSession): ConversationDetails => ({
  id: session.conversationId,
  workspaceId: session.workspaceId,
  engineId: session.engine,
  title:
    useSessionRegistry.getState().sessionsById[session.conversationId]?.agentName ?? session.title,
  folder: session.folder,
});
