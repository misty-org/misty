import {
  chatEffort,
  choicesForTurn,
  effectivePermissionMode,
  useCollaborationStore,
} from "@features/agents/composerControls";
import { resolveEngineMode } from "@misty/agent-kit/engines/engineModes";
import { agentOn } from "./agentsElsewhere";

/**
 * The model, effort and mode a turn there gets. Only what that computer's own agent offers is sent, so a choice
 * made for another agent falls back to that agent's own.
 */
export async function choicesElsewhere(
  hostId: string,
  engine: string,
  account: string,
  conversationId: string,
): Promise<{ model?: string; effort?: string; mode?: string }> {
  const agent = await agentOn(hostId, engine);
  if (!agent) return {};
  const [chosen, kept] = await Promise.all([
    choicesForTurn(account, conversationId),
    useCollaborationStore.getState().load(conversationId),
  ]);
  const { draftPermissionMode, draftMode } = useCollaborationStore.getState();
  const model = agent.models.find((item) => item.id === chosen.model);
  const mode = resolveEngineMode(
    agent.modes,
    effectivePermissionMode(kept, draftPermissionMode),
    (kept?.mode ?? draftMode) === "plan",
  );
  const effort = model
    ? chatEffort({ engine, modelId: model.id, model, chosen: chosen.effort })
    : "";
  return { model: model?.id, effort: effort || undefined, mode: mode?.id };
}
