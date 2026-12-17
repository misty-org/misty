import { readAPISessionGeneration, isAPISessionTransitioning } from "@/api/client/session";
import { agentAccountId, loadRunEntry, usePersonalAgentsStore } from "@/features/agents";
import { spaceWindow, useProfileWindowStore } from "@/features/app-windows";
import { spacesAPI } from "@/features/spaces/api/api";
import { useSpacesStore } from "@/features/spaces/list/use_spaces_store";
import { chatAccess } from "./hooks/use_space_chat_access";
import { reviewToolDraft } from "./mention_runs";
import { conversationName } from "./sidebar/conversation_groups";

// Capture the owner before resolving the host or making any asynchronous lookup.
// The caller can only supply text and a destination in the original Space.
export function draftForRun(
  runId: string,
  spaceId: string,
  signal: AbortSignal,
  lifetime: AbortSignal,
) {
  const session = readAPISessionGeneration();
  const user = agentAccountId();
  const { profile, windowId } = useProfileWindowStore.getState();
  function owner() {
    const window = useProfileWindowStore.getState();
    const state = useSpacesStore.getState();
    const space = state.spaces.find((s) => s.id === spaceId);
    if (
      !runId ||
      !user ||
      !space ||
      state.referenceOnly ||
      signal.aborted ||
      lifetime.aborted ||
      readAPISessionGeneration() !== session ||
      isAPISessionTransitioning() ||
      user !== agentAccountId() ||
      window.profile.id !== profile.id ||
      window.windowId !== windowId ||
      spaceWindow().spaceId !== spaceId
    )
      throw Error("Reopen the original Space to review drafts.");
    return space;
  }
  return async (channelId: string, body: string) => {
    owner();
    if (!channelId || !body.trim() || body.length > 3000) throw Error("Invalid message draft.");
    const run = await loadRunEntry(runId);
    owner();
    if (
      !run ||
      run.runId !== runId ||
      run.account !== user ||
      run.spaceId !== spaceId ||
      run.collaborationMode === "plan"
    ) {
      throw Error("This run can’t prepare a draft for that Space.");
    }
    const { conversations } = await spacesAPI.conversations(spaceId);
    const space = owner();
    const chat = conversations.find((c) => c.id === channelId && c.space_id === spaceId);
    if (
      !chat ||
      chat.kind !== "text" ||
      chat.readable === false ||
      chat.archived_at ||
      chat.left_at ||
      !chatAccess(space, chat, false).canWriteMessages
    ) {
      throw Error("That Team chat is unavailable or read-only.");
    }
    const directory = usePersonalAgentsStore.getState();
    const agent =
      directory.accountId === user
        ? directory.agents.find((item) => item.id === run.agentId)
        : undefined;
    reviewToolDraft(
      {
        sender: user,
        spaceId,
        conversationId: chat.id,
        channelName: conversationName(chat, user),
        agent: { agent_id: run.agentId, agent_name: agent?.name || "Agent" },
        text: "",
      },
      body,
    );
  };
}
