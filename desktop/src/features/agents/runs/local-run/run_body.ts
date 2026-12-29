import { browserAvailable } from "@/shared/platform/os";
import {
  selectedWorkerRef,
  validWorkerSelection,
} from "@/features/agents/tools/orchestration/worker_selection";
import { mistyEngine, modelNamed, usablePick } from "@misty/work/engines/engine_models";
import { engineModels } from "@/features/agents/engines/engines_api";
import { chatEffort } from "@/features/agents/conversations/composer/controls/engine_options";
import { defaultEngineId } from "@/features/agents/engines/engine_run";
import { resolveEngineMode } from "@misty/work/engines/engine_modes";
import { engineModesFor } from "@/features/agents/engines/engine_modes";
import { DEFAULT_PERMISSION_MODE } from "@/features/agents/plans/permission_mode";
import { agentAccountId, isSignedIn } from "@/features/agents/personal/agent_account";
import {
  blankConversationState,
  collaborationOf,
  readConversationState,
} from "@/features/agents/local_run";
import { computerName } from "@/features/agents/local_run";
import { invoke } from "@/native/invoke";
import { localAttachmentsForRun } from "@/features/agents/conversations/composer/local_attachments";
import { choicesForTurn } from "@/features/agents/conversations/composer/controls/composer_choices";
import { toServerInvocation } from "@/features/agents/runs/invocations/server_invocation";
import type { AiInvocationDeviceContext } from "@misty/work/runs/invocation_types";
import type { AiInvocationRequest } from "@/features/agents/runs/invocations/invocation_request";
import { inferredArtifactKind } from "./artifact_specs";
import { resolveContext, type ResolvedSource } from "./resolved_context";
import { goNow } from "./run_identity";
import { turnLimits, workerLimit } from "./turn_limits";
import {
  resolveEnabledConnectionIds,
  resolveEnabledExtensionIds,
  type DirectConnectionRef,
} from "@/features/extensions/resolve";
import type { ExtensionHubState } from "@/features/extensions/github_repos";

async function deviceNames(contexts: AiInvocationDeviceContext[] | undefined) {
  const name = await computerName();
  return Object.fromEntries((contexts ?? []).map((context) => [context.deviceId, name]));
}

export async function buildRunBody(
  input: AiInvocationRequest,
  runId: string,
  conversationId: string,
): Promise<{
  body: Record<string, unknown>;
  sources: ResolvedSource[];
  requestedKind: string;
  engineId?: string;
  nestedWorkerMaxDepth?: number;
  modelId: string;
  permissionMode: string;
  collaborationMode: AiInvocationRequest["collaborationMode"];
}> {
  const account = agentAccountId();
  const target = input.delegationTarget;
  if (
    target &&
    selectedWorkerRef(target) &&
    (!validWorkerSelection(target) ||
      input.trigger !== "delegated" ||
      !target.parentRunId ||
      input.parentRunId !== target.parentRunId ||
      input.delegatedFrom !== target.parentRunId ||
      target.owner !== account ||
      target.spaceId !== input.spaceId ||
      target.mode.kind !== "asks" ||
      (target.engine !== "claude" && target.engine !== "codex") ||
      input.deviceContexts?.length ||
      conversationId)
  )
    throw new Error("A repository or branch requires a supervised, detached local worker.");
  const signedIn = isSignedIn();
  const now = Date.now();
  const server = toServerInvocation(input);
  const requestedKind =
    input.requestedArtifactKind ??
    inferredArtifactKind(input.surfaceId, input.prompt, Boolean(input.selection));
  const [state, sources, names, attachments, choices] = await Promise.all([
    conversationId
      ? readConversationState(account, conversationId)
      : Promise.resolve(blankConversationState("")),
    resolveContext(input.context, signedIn),
    deviceNames(input.deviceContexts),
    localAttachmentsForRun(account, input.attachmentIds ?? []),
    target ? { model: "", effort: "" as const } : choicesForTurn(account, conversationId),
  ]);
  const saved = input.permissionMode ?? (state.permissionMode || DEFAULT_PERMISSION_MODE);
  const chosenCollaboration = input.collaborationMode ?? (conversationId ? state.mode : undefined);
  // The coordinator selected this child independently of the parent profile.
  const engineId =
    target?.engine ?? (input.engineId || (await defaultEngineId().catch(() => "")) || undefined);
  const onEngine = Boolean(engineId);
  const gemini = engineId === "gemini";
  if (gemini && (target?.worktree || target?.model !== undefined || target?.effort !== undefined))
    throw new Error("Use a supervised Gemini CLI session with its default model.");
  const listedModels = engineId && !target && !gemini ? await engineModels(engineId) : [];
  const modelId = gemini
    ? ""
    : target
      ? (target.model ?? "")
      : engineId
        ? usablePick(engineId, listedModels, choices.model || "")
        : "";
  const mode =
    target?.mode ??
    resolveEngineMode(
      await engineModesFor(onEngine ? engineId : mistyEngine),
      saved,
      chosenCollaboration === "plan",
    );
  if (gemini) {
    if (
      chosenCollaboration === "plan" ||
      saved === "plan" ||
      mode?.native !== "default" ||
      mode.kind !== "asks" ||
      mode.id !== "supervised"
    )
      throw new Error(
        "Gemini CLI requires supervised mode. Check the installed version in Hub › Agents.",
      );
    // A model/effort left by a previous engine must never escape in the
    // top-level invocation or override the CLI’s existing local session.
    server.model_id = undefined;
    server.reasoning_effort = undefined;
    server.thinking_mode = undefined;
  }
  const permissionMode = mode?.id ?? saved;
  const collaborationMode: AiInvocationRequest["collaborationMode"] =
    mode?.kind === "plans" ? "plan" : "act";
  const nestedWorkerMaxDepth = engineId && onEngine ? workerLimit() : undefined;
  const effectiveCapabilities = await resolveRunCapabilities(engineId);
  const body: Record<string, unknown> = {
    ...server,
    ...(!input.delegatedFrom && input.workspaceFolder
      ? { workspace_folder: input.workspaceFolder }
      : {}),
    ...(!input.delegatedFrom && input.page ? { on_page: input.page } : {}),
    ...(target?.worktree ? { worker_worktree: target.worktree } : {}),
    ...(target?.repo !== undefined ? { worker_repo: target.repo } : {}),
    ...(target?.baseBranch !== undefined ? { worker_base_branch: target.baseBranch } : {}),
    account,
    parent_run_id: input.parentRunId,
    engine_mode: mode ? (mode.native ?? mode.id) : undefined,
    permission_mode: mode?.id ?? (saved || undefined),
    collaboration_mode: collaborationMode,
    requested_artifact_kind: requestedKind || undefined,
    conversation_id: conversationId,
    now: goNow(server.timezone, new Date(now)),
    signed_in: signedIn,
    apps_connected: effectiveCapabilities.enabledConnectionIds.length > 0,
    enabled_connection_ids: effectiveCapabilities.enabledConnectionIds,
    enabled_extension_ids: effectiveCapabilities.enabledExtensionIds,
    device_names: names,
    collaboration: collaborationOf(state, now),
    browser: (!input.delegatedFrom && browserAvailable()) || undefined,
    engine:
      engineId && onEngine
        ? {
            id: engineId,
            ...(input.delegatedFrom ? { fresh: true } : {}),
            model: modelId,
            effort: gemini
              ? ""
              : target
                ? (target.effort ?? "")
                : chatEffort({
                    engine: engineId,
                    modelId,
                    model: modelNamed(listedModels, modelId),
                    chosen: choices.effort,
                  }),
            space: input.spaceId || undefined,
            ...(input.parentRunId ? { nested_worker_max_depth: nestedWorkerMaxDepth } : {}),
            caps: turnLimits(engineId).caps,
            resume_after_limit: turnLimits(engineId).resumeAfterLimit || undefined,
          }
        : undefined,
    resolved_context: sources.map(({ kind, title, content }) => ({ kind, title, content })),
    attachments: [
      ...attachments,
      ...(input.images ?? []).map((image, index) => ({
        name: `image-${index + 1}`,
        mime_type: image.mimeType,
        data_url: image.dataUrl,
      })),
      ...(input.files ?? []).map((file) => ({
        name: file.name,
        mime_type: file.mimeType,
        data_url: file.dataUrl,
      })),
    ],
    ...(import.meta.env.DEV && input.evalTurnLimit ? { eval_turn_limit: input.evalTurnLimit } : {}),
  };
  return {
    body,
    sources,
    requestedKind,
    permissionMode,
    collaborationMode,
    engineId,
    modelId,
    nestedWorkerMaxDepth,
  };
}

async function resolveRunCapabilities(engineId?: string): Promise<{
  enabledConnectionIds: string[];
  enabledExtensionIds: string[];
}> {
  const [rawApps, hubState] = await Promise.all([
    invoke<unknown[]>("direct_apps_list").catch(() => [] as unknown[]),
    invoke<ExtensionHubState>("extensions_state_load").catch(() => null),
  ]);
  const connections: DirectConnectionRef[] = rawApps.flatMap((entry, index) => {
    if (typeof entry === "object" && entry !== null) {
      const record = entry as Record<string, unknown>;
      const id = typeof record.id === "string" && record.id ? record.id : `conn-${index}`;
      const url = typeof record.url === "string" ? record.url : undefined;
      return [{ id, url }];
    }
    return [{ id: `conn-${index}` }];
  });
  const bindings = hubState?.bindings ?? {};
  const installedIds = hubState?.installedIds ?? [];
  return {
    enabledConnectionIds: resolveEnabledConnectionIds({ connections, bindings, engineId }),
    enabledExtensionIds: resolveEnabledExtensionIds({ installedIds, bindings, engineId }),
  };
}
