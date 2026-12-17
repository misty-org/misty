import { listEngines } from "@/features/agents/engines/engines_api";
import { agentAccountId } from "@/features/agents/personal/agent_account";
import { rememberRun } from "@/features/agents/local_run";
import { spacesSnapshot } from "@/features/app-windows";
import { invoke } from "@/native/invoke";
import { hasTauriInternals } from "@/shared/platform/tauri";
import { withDeviceRunGrants } from "@/features/agents/runs/invocations/device_run_grants";
import type {
  AiInvocationCreated,
  AiInvocationRequest,
} from "@/features/agents/runs/invocations/invocation_types";
import { rememberArtifactRequest } from "./artifacts";
import { buildRunBody } from "./run_body";
import { conversationIdFor, followAddress, runIdFor } from "./run_identity";
import { runHomeSpace } from "./run_space";
import { channelCoordinator, currentCoordinator } from "./channel_coordinator";

function verifyDelegation(input: AiInvocationRequest) {
  const target = input.delegationTarget;
  if (!target) return;
  if (
    input.trigger !== "delegated" ||
    input.hosted ||
    input.privateAttachmentRun ||
    input.privateWorktreeRun ||
    input.privateScratchRun ||
    input.originDeviceId ||
    input.parentRunId !== target.parentRunId ||
    input.delegatedFrom !== target.parentRunId ||
    input.spaceId !== target.spaceId
  )
    throw new Error("A delegated CLI must run in its parent's local scope.");
  target.verify();
}

export async function startLocalRun(input: AiInvocationRequest): Promise<AiInvocationCreated> {
  (input.privateAttachmentRun ?? input.privateWorktreeRun ?? input.privateScratchRun)?.verify();
  verifyDelegation(input);
  const checking = input.originDeviceId
    ? channelCoordinator(input).catch(() => undefined)
    : undefined;
  const { account, runId, conversationId, deviceContexts, request, built } = await prepare(input);
  const origin = checking && (await checking);
  (input.privateAttachmentRun ?? input.privateWorktreeRun ?? input.privateScratchRun)?.verify();
  verifyDelegation(request);
  const { body, sources, requestedKind, permissionMode, collaborationMode } = built;
  const remembered = { ...request, permissionMode, collaborationMode };
  await rememberRun(runId, conversationId, remembered, deviceContexts, {
    account,
    parentRunId: input.parentRunId,
    notebookKey: input.notebookKey,
    ...(!input.hosted &&
    !input.privateAttachmentRun &&
    !input.privateWorktreeRun &&
    !input.privateScratchRun &&
    ((!input.originDeviceId && !input.channelId) ||
      (origin &&
        origin.account === account &&
        origin.space === request.spaceId &&
        currentCoordinator(origin))) &&
    built.engineId
      ? {
          engineId: built.engineId,
          nestedWorkerMaxDepth: built.nestedWorkerMaxDepth,
          modelId: built.modelId,
          ...(origin ? { coordinatorOrigin: origin } : {}),
        }
      : {}),
  });
  if (requestedKind || (input.selection && input.surfaceId.startsWith("notes")))
    await rememberArtifactRequest({
      runId,
      account,
      requestedKind,
      surfaceId: input.surfaceId,
      selection: input.selection,
      context: input.context,
      sources: sources.map((source) => source.citation),
    }).catch(() => undefined);
  (input.privateAttachmentRun ?? input.privateWorktreeRun ?? input.privateScratchRun)?.verify();
  verifyDelegation(request);
  await invoke("agent_run_start", { runId, body });
  return {
    invocationId: runId,
    conversationId,
    state: "running",
    eventsUrl: followAddress(runId),
  };
}

async function prepare(input: AiInvocationRequest) {
  if (!hasTauriInternals()) throw new Error("Agents run in the Misty app.");
  const account = agentAccountId();
  const worktree = input.privateWorktreeRun;
  const scratch = input.privateScratchRun;
  const localFiles = input.privateAttachmentRun ?? worktree ?? scratch;
  if (
    scratch &&
    (worktree ||
      input.privateAttachmentRun ||
      input.attachmentIds?.length ||
      !input.agentId ||
      !input.engineId ||
      !input.prompt.trim() ||
      input.prompt.trimStart().startsWith("/") ||
      input.trigger !== "message" ||
      input.executionMode !== "user" ||
      (input.permissionMode !== "plan" && input.permissionMode !== "supervised") ||
      (input.permissionMode === "plan") !== (input.collaborationMode === "plan"))
  )
    throw new Error("Use a fresh supervised or plan session for this local request.");
  if (
    worktree &&
    (input.privateAttachmentRun ||
      (input.attachmentIds?.length ?? 0) !== (worktree.reviewedFileIds?.length ?? 0) ||
      worktree.reviewedFileIds?.some((id, i) => input.attachmentIds?.[i] !== id) ||
      !/^comparison_[a-f0-9-]{36}$/.test(input.conversationId ?? "") ||
      !/^(?:[a-f0-9]{40}|[a-f0-9]{64})$/.test(worktree.base) ||
      !input.modelId ||
      input.modelId === "default" ||
      input.trigger !== "message" ||
      input.executionMode !== "user" ||
      !input.prompt.trim() ||
      input.prompt.trimStart().startsWith("/"))
  )
    throw new Error("Start the comparison from a fresh local worktree.");
  if (
    localFiles &&
    (localFiles.accountId !== account ||
      !account ||
      (!worktree && !scratch && !input.attachmentIds?.length) ||
      input.hosted ||
      input.parentRunId ||
      input.originDeviceId ||
      input.memoryConversationId ||
      input.selection ||
      input.taskId ||
      input.historyNotes ||
      input.computerUse ||
      input.requestedArtifactKind ||
      input.channelId ||
      input.spaceId ||
      (!worktree && input.conversationId) ||
      input.deviceContexts?.length ||
      input.images?.length ||
      input.capture ||
      input.historyTurns?.length ||
      input.delegatedFrom ||
      input.context.length)
  ) {
    throw new Error("Start the private run from a local draft.");
  }
  if (scratch) {
    const local = (await listEngines()).find((entry) => entry.id === input.engineId);
    scratch.verify();
    if (!local?.installed || local.supportsPrivateScratch !== true)
      throw new Error("This CLI or desktop version cannot run a private scratch session.");
  }
  const asked =
    input.spaceId && spacesSnapshot().spaces.some((space) => space.id === input.spaceId)
      ? input.spaceId
      : "";
  // A private file review has its own working folder and CLI session. Never
  // reuse a channel's synchronized folder, Space memory or tool destination.
  // An empty parent Space means Personal. A child must never switch to an agent's home.
  if (input.delegatedFrom && input.spaceId && !asked)
    throw new Error("The parent run's Space is no longer available.");
  const spaceId = localFiles
    ? ""
    : input.delegatedFrom
      ? asked
      : asked || (await runHomeSpace(account, input.agentId));
  const runId = await runIdFor(account, input.idempotencyKey);
  const conversationId = scratch
    ? "scratch_" + crypto.randomUUID()
    : input.delegatedFrom
      ? ""
      : (input.conversationId ?? (await conversationIdFor(account, input.idempotencyKey)));
  const deviceContexts = scratch
    ? []
    : await withDeviceRunGrants(input.deviceContexts, input.agentId, conversationId || runId);
  const request: AiInvocationRequest = {
    ...input,
    deviceContexts,
    conversationId,
    spaceId,
  };
  localFiles?.verify();
  const built = await buildRunBody(request, runId, conversationId);
  return { account, runId, conversationId, deviceContexts, request, built };
}
