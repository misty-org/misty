import { agentAccountId } from "@/features/agents/personal/agent_account";
import { rememberRun } from "@/features/agents/local_run";
import { spacesSnapshot } from "@/features/app-windows";
import { invoke } from "@/native/invoke";
import { hasTauriInternals } from "@/shared/platform/tauri";
import type { AiInvocationCreated } from "@misty/work/runs/invocation_types";
import type { AiInvocationRequest } from "@/features/agents/runs/invocations/invocation_request";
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
  const { account, runId, conversationId, request, built } = await prepare(input);
  verifyDelegation(request);
  const { body, permissionMode, collaborationMode } = built;
  const remembered = { ...request, permissionMode, collaborationMode };
  await rememberRun(runId, conversationId, remembered, {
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
  verifyDelegation(request);
  await invoke("agent_run_start", { runId, body });
  return {
    invocationId: runId,
    conversationId,
    state: "running",
    eventsUrl: followAddress(runId),
  };
}

/** A request as the engine gets it, without starting anything. */
export async function runBodyOf(input: AiInvocationRequest): Promise<Record<string, unknown>> {
  return (await prepare(input)).built.body;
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
  const request: AiInvocationRequest = { ...input, conversationId, spaceId };
  const built = await buildRunBody(request, runId, conversationId);
  return { account, runId, conversationId, request, built };
}
