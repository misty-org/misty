import {
  defaultAgentOf,
  usePersonalAgentsStore,
} from "@/features/agents/personal/personal_agents_store";
import { useMistyStore } from "@/features/agents/conversations/state/use_misty_store";
import { openAgentThread } from "@/features/agents/threads/open_agent_thread";
import type {
  AiArtifactKind,
  AiSelectionSnapshot,
  AiSurfaceId,
} from "@/features/agents/runs/invocations/invocation_types";
import type { GlobalAiContextRef } from "@/features/agents/conversations/state/conversation_types";

export interface MistyHandoff {
  agentId?: string;
  prompt?: string;
  accountId?: string;
  context?: GlobalAiContextRef[];
  selection?: AiSelectionSnapshot;
  paneId?: string;
  surfaceId?: AiSurfaceId;
  requestedArtifactKind?: AiArtifactKind;
}

export async function openMisty(input: MistyHandoff = {}) {
  const state = useMistyStore.getState();
  if (input.accountId && state.accountId !== input.accountId)
    throw new Error("The Misty account changed.");
  if (input.prompt !== undefined && state.query.trim() && input.prompt !== state.query)
    throw new Error("Finish or clear the current draft before opening a different prompt.");
  if (input.prompt !== undefined) useMistyStore.setState({ query: input.prompt });
  const agentId =
    input.agentId ||
    state.selectedAgentId ||
    defaultAgentOf(usePersonalAgentsStore.getState().agents)?.id ||
    "";
  if (agentId) openAgentThread(agentId);
}
