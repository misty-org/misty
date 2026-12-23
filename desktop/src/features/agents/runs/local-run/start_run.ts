import { agentAccountId } from "@/features/agents/personal/agent_account";
import { rememberRun } from "@/features/agents/local_run";
import { spacesSnapshot } from "@/features/app-windows";
import { invoke } from "@/native/invoke";
import { hasTauriInternals } from "@/shared/platform/tauri";
import { withDeviceRunGrants } from "@/features/agents/runs/invocations/device_run_grants";
import type { AiInvocationCreated } from "@misty/work/runs/invocation_types";
import type { AiInvocationRequest } from "@/features/agents/runs/invocations/invocation_request";
import { rememberArtifactRequest } from "./artifacts";
import { buildRunBody } from "./run_body";
import { conversationIdFor, followAddress, runIdFor } from "./run_identity";

function verifyDelegation(input: AiInvocationRequest) {
  const target = input.delegationTarget;
  if (!target) return;
  if (
    input.trigger !== "delegated" ||
    input.parentRunId !== target.parentRunId ||
    input.delegatedFrom !== target.parentRunId ||
    input.spaceId !== target.spaceId
  )
    throw new Error("A delegated CLI must run in its parent's local scope.");
  target.verify();
}

export async function startLocalRun(input: AiInvocationRequest): Promise<AiInvocationCreated> {
  verifyDelegation(input);
  const { account, runId, conversationId, deviceContexts, request, built } = await prepare(input);
  verifyDelegation(request);
  const { body, sources, requestedKind, permissionMode, collaborationMode } = built;
  const remembered = { ...request, permissionMode, collaborationMode };
  await rememberRun(runId, conversationId, remembered, deviceContexts, {
    account,
    parentRunId: input.parentRunId,
    notebookKey: input.notebookKey,
    ...(built.engineId
      ? {
          engineId: built.engineId,
          nestedWorkerMaxDepth: built.nestedWorkerMaxDepth,
          modelId: built.modelId,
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
  const asked =
    input.spaceId && spacesSnapshot().spaces.some((space) => space.id === input.spaceId)
      ? input.spaceId
      : "";
  // An empty parent Space means Personal.
  if (input.delegatedFrom && input.spaceId && !asked)
    throw new Error("The parent run's Space is no longer available.");
  const spaceId = asked;
  const runId = await runIdFor(account, input.idempotencyKey);
  const conversationId = input.delegatedFrom
    ? ""
    : (input.conversationId ?? (await conversationIdFor(account, input.idempotencyKey)));
  const deviceContexts = await withDeviceRunGrants(
    input.deviceContexts,
    input.agentId,
    conversationId || runId,
  );
  const request: AiInvocationRequest = {
    ...input,
    deviceContexts,
    conversationId,
    spaceId,
  };
  const built = await buildRunBody(request, runId, conversationId);
  return { account, runId, conversationId, deviceContexts, request, built };
}
