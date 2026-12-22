import {
  selectedWorkerRef,
  validWorkerSelection,
} from "@/features/agents/tools/orchestration/worker_selection";
import {
  engineModels,
  listEngineModels,
  mistyEngine,
  modelNamed,
  usablePick,
} from "@/features/agents/engines/engines_api";
import { effectiveEffort } from "@/features/agents/conversations/composer/controls/engine_options";
import { defaultEngineId } from "@/features/agents/engines/engine_run";
import { engineModesFor, resolveEngineMode } from "@/features/agents/engines/engine_modes";
import { DEFAULT_PERMISSION_MODE } from "@/features/agents/plans/permission_mode";
import { takeComputerUseAttachment } from "@/features/computer-use/computer_use_attachment";
import { agentAccountId, isSignedIn } from "@/features/agents/personal/agent_account";
import {
  blankConversationState,
  collaborationOf,
  readConversationState,
} from "@/features/agents/local_run";
import { computerName } from "@/features/agents/local_run";
import { personalAgentFor } from "@/features/agents/personal/personal_agents_store";
import { kitOf } from "@/features/agents/kit/agent_kit";
import { rememberRunAgent } from "./run_agents";
import { useUserStore } from "@/features/account/core";
import { homeSpaceOf } from "@/features/agents/personal/agent_home_space";
import { invoke } from "@/native/invoke";
import { localAttachmentsForRun } from "@/features/agents/conversations/composer/local_attachments";
import {
  choicesForTurn,
  takeBrowserAttachment,
} from "@/features/agents/conversations/composer/controls/composer_choices";
import { acceptsPrivateCheck } from "@/features/agents/runs/invocations/private_check_scope";
import { toServerInvocation } from "@/features/agents/runs/invocations/server_invocation";
import type {
  AiInvocationDeviceContext,
  AiInvocationRequest,
} from "@/features/agents/runs/invocations/invocation_types";
import { inferredArtifactKind } from "./artifact_specs";
import { resolveContext, type ResolvedSource } from "./resolved_context";
import { goNow } from "./run_identity";
import { turnLimits, workerLimit } from "./turn_limits";
import { teammateClaimsNote } from "@/features/agents/now/teammates";
import { useMistyStore } from "@/features/agents/conversations/state/use_misty_store";
import { projectNames } from "@/features/agents/personal/project_names";
import { spacesGateway } from "@/features/agents/spaces-gateway/spaces_gateway";
import type { AgentProfile } from "@/shared/schemas";

const placeholderTitle = "New conversation";

const noProjectName = async () => "";

interface ChatFacts {
  title: string | null;
  priorRuns: string[];
}

async function chatFacts(conversationId: string, runId: string): Promise<ChatFacts> {
  const chat = useMistyStore.getState().conversations.find((item) => item.id === conversationId);
  const title = chat?.title?.trim();
  const opening = chat?.messages.find((message) => message.role === "user")?.content.slice(0, 56);
  return {
    title: title && title !== placeholderTitle && title !== opening?.trim() ? title : null,
    priorRuns: [
      ...new Set(
        (chat?.messages ?? [])
          .flatMap((message) => (message.invocationId ? [message.invocationId] : []))
          .filter((id) => id !== runId),
      ),
    ].reverse(),
  };
}

async function priorWriteReceipts(priorRuns: string[], agentId: string | undefined) {
  if (!agentId || !priorRuns.length) return "";
  const receipts = await invoke<unknown[]>("agent_run_receipts", { runIds: priorRuns }).catch(
    () => [],
  );
  return receipts.length ? JSON.stringify(receipts) : "";
}

async function deviceNames(contexts: AiInvocationDeviceContext[] | undefined) {
  const name = await computerName();
  return Object.fromEntries((contexts ?? []).map((context) => [context.deviceId, name]));
}

async function hubFacts(spaceId: string, agent: AgentProfile | null | undefined) {
  if (!spaceId || agent?.origin !== "orchestrator") return undefined;
  const hub = await spacesGateway
    .get()
    .spaceRequest<{ agent_id?: string; skills?: string[] }>(
      `/spaces/${encodeURIComponent(spaceId)}/core`,
    );
  return hub.agent_id === agent.id ? { skills: hub.skills ?? [] } : undefined;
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
  const worktree = input.privateWorktreeRun;
  const scratch = input.privateScratchRun;
  const isolated = input.privateAttachmentRun ?? worktree ?? scratch;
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
      input.hosted ||
      input.channelId ||
      input.originDeviceId ||
      input.deviceContexts?.length ||
      conversationId ||
      isolated)
  )
    throw new Error("A repository or branch requires a supervised, detached local worker.");
  const signedIn = isSignedIn();
  const agentId = input.agentId ?? "";
  const now = Date.now();
  const server = toServerInvocation(input);
  const requestedKind = isolated
    ? ""
    : (input.requestedArtifactKind ??
      inferredArtifactKind(input.surfaceId, input.prompt, Boolean(input.selection)));
  const [chat, state, sources, names, attachments, agent, choices] = await Promise.all([
    chatFacts(conversationId, runId),
    conversationId
      ? readConversationState(account, conversationId)
      : Promise.resolve(blankConversationState("")),
    resolveContext(input.context, signedIn),
    deviceNames(input.deviceContexts),
    localAttachmentsForRun(account, input.attachmentIds ?? []),
    input.agentDefinition
      ? Promise.resolve(input.agentDefinition)
      : personalAgentFor(account, agentId),
    worktree
      ? { model: input.modelId ?? "", effort: worktree.effort }
      : scratch
        ? { model: input.modelId ?? "", effort: input.reasoningEffort ?? "" }
        : target
          ? { model: "", effort: "" as const }
          : choicesForTurn(account, conversationId),
  ]);
  if (agent) rememberRunAgent(runId, agent);
  const saved = input.permissionMode ?? (state.permissionMode || DEFAULT_PERMISSION_MODE);
  const chosenCollaboration = input.collaborationMode ?? (conversationId ? state.mode : undefined);
  // The coordinator selected this child independently of the parent profile.
  const engineId =
    target?.engine ??
    (agent?.engine && agent.engine !== mistyEngine
      ? agent.engine
      : input.engineId || (await defaultEngineId().catch(() => "")) || undefined);
  const onEngine = Boolean(engineId);
  const gemini = engineId === "gemini";
  if (
    gemini &&
    (isolated ||
      target?.worktree ||
      input.hosted ||
      target?.model !== undefined ||
      target?.effort !== undefined)
  )
    throw new Error("Use a supervised Gemini CLI session with its default model.");
  const listedModels =
    engineId && !target && !gemini
      ? await (worktree || scratch ? listEngineModels(engineId) : engineModels(engineId))
      : [];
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
        "Gemini CLI requires supervised mode. Check the installed version in Settings.",
      );
    // A model/effort left by a previous engine must never escape in the
    // top-level invocation or override the CLI’s existing local session.
    server.model_id = undefined;
    server.reasoning_effort = undefined;
    server.thinking_mode = undefined;
  }
  if (isolated) {
    isolated.verify();
    if (
      !agent?.enabled ||
      agent.id !== input.agentId ||
      account !== isolated.accountId ||
      (engineId !== "claude" && engineId !== "codex") ||
      (mode?.kind !== "asks" && mode?.kind !== "plans") ||
      (chosenCollaboration === "plan" && mode.kind !== "plans")
    )
      throw new Error(
        "Choose Claude Code or Codex with supervised or plan mode for a private run.",
      );
    if (
      worktree &&
      (engineId !== input.engineId ||
        modelId !== input.modelId ||
        !listedModels.some((model) => model.id === modelId) ||
        mode.id !== input.permissionMode)
    )
      throw new Error("The selected CLI, model or permission mode changed.");
    if (
      scratch &&
      (engineId !== input.engineId ||
        mode.id !== input.permissionMode ||
        (input.modelId &&
          (modelId !== input.modelId || !listedModels.some((entry) => entry.id === input.modelId))))
    )
      throw new Error("This local agent’s CLI, model or permission mode changed.");
    const ids = input.attachmentIds ?? [];
    if (
      (worktree
        ? ids.length !== (worktree.reviewedFileIds?.length ?? 0)
        : scratch
          ? ids.length !== 0
          : !ids.length) ||
      worktree?.reviewedFileIds?.some((id, i) => id !== ids[i]) ||
      ids.length !== attachments.length ||
      new Set(ids).size !== ids.length ||
      attachments.some(
        (file, index) =>
          file.id !== ids[index] ||
          !file.data_url ||
          !file.data_url.startsWith(`data:${file.mime_type};base64,`),
      )
    ) {
      throw new Error("A file could not be prepared on this Mac. Reattach it and try again.");
    }
  }
  const permissionMode = mode?.id ?? saved;
  const memorySpace = agent && !agent.system_managed ? homeSpaceOf(agent) : "";
  const sameSpace = !input.delegatedFrom || memorySpace === input.spaceId;
  const memoryProject =
    !isolated && sameSpace && agent && !agent.system_managed ? agent.project_id || "" : "";
  const projectName = memoryProject
    ? await (projectNames.maybe() ?? noProjectName)(
        memorySpace || input.spaceId || "",
        memoryProject,
      ).catch(() => "")
    : "";
  const collaborationMode: AiInvocationRequest["collaborationMode"] =
    mode?.kind === "plans" ? "plan" : "act";
  const nestedWorkerMaxDepth = engineId && onEngine && !isolated ? workerLimit() : undefined;
  // A local thread lease belongs to the exact person message. Keep this
  // out of the shared server serializer, delegated runs and hosted turns.
  const directThread =
    !isolated &&
    !target &&
    !input.hosted &&
    !input.delegatedFrom &&
    !input.parentRunId &&
    !input.taskId &&
    input.executionMode === "user" &&
    input.trigger === "message" &&
    input.channelId &&
    input.spaceId &&
    input.agentId &&
    input.originDeviceId &&
    input.windowLabel &&
    conversationId &&
    input.conversationId === conversationId;
  const body: Record<string, unknown> = {
    ...server,
    ...(directThread && input.threadPromptId ? { thread_prompt_id: input.threadPromptId } : {}),
    ...(acceptsPrivateCheck(account, input) ? { private_secret_check: true } : {}),
    ...(input.privateAttachmentRun || worktree?.reviewedFileIds?.length
      ? { private_attachments: true }
      : {}),
    ...(scratch ? { private_scratch: true } : {}),
    ...(worktree ? { private_worktree: worktree.base } : {}),
    ...(!isolated && !input.delegatedFrom && input.workspaceFolder
      ? { workspace_folder: input.workspaceFolder }
      : {}),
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
    apps_connected: isolated ? false : await appsConnected(),
    device_names: names,
    collaboration: collaborationOf(state, now),
    conversation_title: chat.title,
    project_name: projectName || undefined,
    agent_kit: agent && !input.hosted && !isolated ? kitOf(agent) : undefined,
    hosted: input.hosted || undefined,
    hub: isolated
      ? undefined
      : await hubFacts(
          input.spaceId || (agent && !input.delegatedFrom ? homeSpaceOf(agent) : ""),
          agent,
        ),
    agent: agent
      ? {
          name: agent.name,
          role: agent.role ?? "",
          instructions: agent.instructions.trim(),
        }
      : undefined,
    agent_memory:
      memoryProject && engineId && onEngine
        ? {
            space_id: memorySpace,
            project_id: memoryProject,
            by: useUserStore.getState().me?.username?.trim() || "",
            person: useUserStore.getState().me?.id || "",
            conversation_id: input.memoryConversationId || undefined,
          }
        : undefined,
    computer_use:
      isolated || input.delegatedFrom
        ? undefined
        : input.computerUse || takeComputerUseAttachment(conversationId) || undefined,
    browser:
      isolated || input.delegatedFrom
        ? undefined
        : takeBrowserAttachment(conversationId) || undefined,
    engine:
      engineId && onEngine
        ? {
            id: engineId,
            ...(isolated || input.delegatedFrom ? { fresh: true } : {}),
            model: modelId,
            effort: gemini
              ? ""
              : target
                ? (target.effort ?? "")
                : effectiveEffort({
                    engine: engineId,
                    modelId,
                    model: modelNamed(listedModels, modelId),
                    chosen: choices.effort,
                  }),
            space: input.spaceId || undefined,
            channel: input.channelId || input.memoryConversationId || undefined,
            teammates: isolated ? undefined : teammateClaimsNote() || undefined,
            ...(input.parentRunId ? { nested_worker_max_depth: nestedWorkerMaxDepth } : {}),
            caps: turnLimits(engineId).caps,
            resume_after_limit: (!isolated && turnLimits(engineId).resumeAfterLimit) || undefined,
          }
        : undefined,
    resolved_context: sources.map(({ kind, title, content }) => ({ kind, title, content })),
    prior_write_receipts: await priorWriteReceipts(chat.priorRuns, input.agentId),
    attachments: [
      ...attachments,
      ...(input.images ?? []).map((image, index) => ({
        name: `image-${index + 1}`,
        mime_type: image.mimeType,
        data_url: image.dataUrl,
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

async function appsConnected(): Promise<boolean> {
  const apps = await invoke<unknown[]>("direct_apps_list").catch(() => [] as unknown[]);
  return apps.length > 0;
}
