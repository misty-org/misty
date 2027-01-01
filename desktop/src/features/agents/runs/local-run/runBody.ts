import { browserAvailable } from "@shared/platform/os";
import {
  selectedWorkerRef,
  validWorkerSelection,
} from "@features/agents/tools/orchestration/workerSelection";
import { mistyEngine, modelNamed, usablePick } from "@misty/agent-kit/engines/engineModels";
import { engineModels } from "@features/agents/engines/enginesApi";
import { chatEffort } from "@features/agents/conversations/composer/controls/engineOptions";
import { defaultEngineId } from "@features/agents/engines/engineRun";
import { resolveEngineMode } from "@misty/agent-kit/engines/engineModes";
import { engineModesFor } from "@features/agents/engines/engineModes";
import { DEFAULT_PERMISSION_MODE } from "@features/agents/plans/permissionMode";
import { agentAccountId, isSignedIn } from "@features/agents/personal/agentAccount";
import {
  blankConversationState,
  collaborationOf,
  readConversationState,
} from "@features/agents/localRun";
import { invoke } from "@api/native/invoke";
import { localAttachmentsForRun } from "@features/agents/conversations/composer/localAttachments";
import {
  choicesForTurn,
  profileIdForEngine,
} from "@features/agents/conversations/composer/controls/composerChoices";
import { toServerInvocation } from "@features/agents/runs/invocations/serverInvocation";
import type { AiInvocationRequest } from "@features/agents/runs/invocations/invocationRequest";
import { goNow } from "./runIdentity";
import { turnLimits, workerLimit } from "./turnLimits";
import {
  resolveEnabledConnectionIds,
  resolveEnabledExtensionIds,
  type DirectConnectionRef,
} from "@features/settings/extensions/resolve";
import type { ExtensionHubState } from "@features/settings/extensions/githubRepos";

export async function buildRunBody(
  input: AiInvocationRequest,
  runId: string,
  conversationId: string,
): Promise<{
  body: Record<string, unknown>;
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
      conversationId)
  )
    throw new Error("A repository or branch requires a supervised, detached local worker.");
  const now = Date.now();
  const server = toServerInvocation(input);
  const [state, attachments, choices] = await Promise.all([
    conversationId
      ? readConversationState(account, conversationId)
      : Promise.resolve(blankConversationState("")),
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
  const offered = target ? [] : await engineModesFor(onEngine ? engineId : mistyEngine);
  const mode =
    target?.mode ??
    // Buddy never asks about everything, so an agent without Full access gets the next freest mode.
    ((input.buddyChat && offered.find(({ kind }) => kind === "no_asking")) ||
      resolveEngineMode(
        offered,
        input.buddyChat ? "accept-edits" : saved,
        !input.buddyChat && chosenCollaboration === "plan",
      ));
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
    ...(input.fresh ? { fresh: true } : {}),
    ...(input.shownFiles?.length ? { shown_files: input.shownFiles } : {}),
    ...(input.turnSettings ? { turn_settings: input.turnSettings } : {}),
    parent_run_id: input.parentRunId,
    engine_mode: mode ? (mode.native ?? mode.id) : undefined,
    permission_mode: mode?.id ?? (saved || undefined),
    collaboration_mode: collaborationMode,
    conversation_id: conversationId,
    now: goNow(server.timezone, new Date(now)),
    signed_in: isSignedIn(),
    apps_connected: effectiveCapabilities.enabledConnectionIds.length > 0,
    enabled_connection_ids: effectiveCapabilities.enabledConnectionIds,
    enabled_extension_ids: effectiveCapabilities.enabledExtensionIds,
    collaboration: collaborationOf(state),
    browser: (!input.delegatedFrom && browserAvailable()) || undefined,
    engine:
      engineId && onEngine
        ? {
            id: engineId,
            ...(input.delegatedFrom || input.fresh ? { fresh: true } : {}),
            model: modelId,
            ...(profileIdForEngine(choices, engineId)
              ? { profile_id: profileIdForEngine(choices, engineId) }
              : {}),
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
            max_resume_wait_ms: turnLimits(engineId).maxResumeWaitMs,
          }
        : undefined,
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
  };
  return {
    body,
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
  const managedSkillIds =
    (
      hubState as (ExtensionHubState & { managedSkills?: { skillId: string }[] }) | null
    )?.managedSkills?.map((skill) => skill.skillId) ?? [];
  const installedIds = [...new Set([...(hubState?.installedIds ?? []), ...managedSkillIds])];
  return {
    enabledConnectionIds: resolveEnabledConnectionIds({ connections, bindings, engineId }),
    enabledExtensionIds: resolveEnabledExtensionIds({ installedIds, bindings, engineId }),
  };
}
