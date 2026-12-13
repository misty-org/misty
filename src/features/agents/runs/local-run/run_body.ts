import {
  engineModels,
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
import { toServerInvocation } from "@/features/agents/runs/invocations/server_invocation";
import type {
  AiInvocationDeviceContext,
  AiInvocationRequest,
} from "@/features/agents/runs/invocations/invocation_types";
import { inferredArtifactKind } from "./artifact_specs";
import { resolveContext, type ResolvedSource } from "./resolved_context";
import { goNow } from "./run_identity";
import { turnLimits } from "./turn_limits";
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
  permissionMode: string;
  collaborationMode: AiInvocationRequest["collaborationMode"];
}> {
  const account = agentAccountId();
  const signedIn = isSignedIn();
  const agentId = input.agentId ?? "";
  const now = Date.now();
  const server = toServerInvocation(input);
  const requestedKind =
    input.requestedArtifactKind ??
    inferredArtifactKind(input.surfaceId, input.prompt, Boolean(input.selection));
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
    choicesForTurn(account, conversationId),
  ]);
  if (agent) rememberRunAgent(runId, agent);
  const saved = input.permissionMode ?? (state.permissionMode || DEFAULT_PERMISSION_MODE);
  const chosenCollaboration = input.collaborationMode ?? (conversationId ? state.mode : undefined);
  const engineId =
    agent?.engine && agent.engine !== mistyEngine
      ? agent.engine
      : input.engineId || (await defaultEngineId().catch(() => "")) || undefined;
  const onEngine = Boolean(engineId);
  const listedModels = engineId ? await engineModels(engineId) : [];
  const modelId = engineId ? usablePick(engineId, listedModels, choices.model || "") : "";
  const mode = resolveEngineMode(
    await engineModesFor(onEngine ? engineId : mistyEngine),
    saved,
    chosenCollaboration === "plan",
  );
  const permissionMode = mode?.id ?? saved;
  const memoryProject = agent && !agent.system_managed ? agent.project_id || "" : "";
  const memorySpace = agent && !agent.system_managed ? homeSpaceOf(agent) : "";
  const projectName = memoryProject
    ? await (projectNames.maybe() ?? noProjectName)(
        memorySpace || input.spaceId || "",
        memoryProject,
      ).catch(() => "")
    : "";
  const collaborationMode: AiInvocationRequest["collaborationMode"] =
    mode?.kind === "plans" ? "plan" : "act";
  const body: Record<string, unknown> = {
    ...server,
    account,
    parent_run_id: input.parentRunId,
    engine_mode: mode ? (mode.native ?? mode.id) : undefined,
    permission_mode: mode?.id ?? (saved || undefined),
    collaboration_mode: collaborationMode,
    requested_artifact_kind: requestedKind || undefined,
    conversation_id: conversationId,
    now: goNow(server.timezone, new Date(now)),
    signed_in: signedIn,
    apps_connected: await appsConnected(),
    device_names: names,
    collaboration: collaborationOf(state, now),
    conversation_title: chat.title,
    project_name: projectName || undefined,
    agent_kit: agent && !input.hosted ? kitOf(agent) : undefined,
    hosted: input.hosted || undefined,
    hub: await hubFacts(input.spaceId || (agent ? homeSpaceOf(agent) : ""), agent),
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
    computer_use: input.computerUse || takeComputerUseAttachment(conversationId) || undefined,
    browser: takeBrowserAttachment(conversationId) || undefined,
    engine:
      engineId && onEngine
        ? {
            id: engineId,
            model: modelId,
            effort: effectiveEffort({
              engine: engineId,
              modelId,
              model: modelNamed(listedModels, modelId),
              chosen: choices.effort,
            }),
            space: input.spaceId || undefined,
            channel: input.channelId || input.memoryConversationId || undefined,
            teammates: teammateClaimsNote() || undefined,
            caps: turnLimits(engineId).caps,
            resume_after_limit: turnLimits(engineId).resumeAfterLimit || undefined,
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
  return { body, sources, requestedKind, permissionMode, collaborationMode };
}

async function appsConnected(): Promise<boolean> {
  const apps = await invoke<unknown[]>("direct_apps_list").catch(() => [] as unknown[]);
  return apps.length > 0;
}
