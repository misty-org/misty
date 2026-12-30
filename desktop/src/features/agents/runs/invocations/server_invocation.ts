import { currentProfile } from "@/features/app-windows";
import type { AiInvocationRequest } from "./invocation_request";

export function toServerInvocation(input: AiInvocationRequest) {
  return {
    mode: input.mode,
    surface_id: input.surfaceId,
    trigger: input.trigger,
    prompt: input.prompt,
    collaboration_mode: input.collaborationMode,
    permission_mode: input.permissionMode,
    attachment_ids: input.attachmentIds,
    agent_id: input.agentId,
    task_id: input.taskId,
    execution_mode: input.executionMode,
    window_label: input.windowLabel,
    space_id: input.spaceId || undefined,
    profile: input.profile ?? currentProfile().id,
    history_turns: input.historyTurns?.length ? input.historyTurns : undefined,
    model_id: input.modelId,
    reasoning_effort: input.reasoningEffort,
    conversation_id: input.conversationId,
    idempotency_key: input.idempotencyKey,
    delegated_from: input.delegatedFrom,
    timezone: input.timezone ?? Intl.DateTimeFormat().resolvedOptions().timeZone ?? "UTC",
  };
}
