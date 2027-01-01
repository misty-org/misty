// The launch RPC can succeed just before the parent window loses the reply.
// Recover only an existing native invocation. A prepared run context alone
// does not prove that a process started, and recovery must never launch one.
import { runIdFor } from "@features/agents/runs/local-run/runIdentity";
import { readRunFollow } from "@features/agents/runs/invocations/invocationSubscription";
import { recordedRuns, type RunEntry } from "@features/agents/tools/runContexts";
import { delegationHash, delegationKey, saveChild } from "@features/agents/tools/delegationTools";
import type { Dispatch } from "./state";
import {
  workerSelection,
  sameWorkerSelection,
  recordedSelection,
  validWorkerSelection,
} from "./workerSelection";

export const callFor = (row: Dispatch) => "orchestration:" + row.id;
export const assignment = (row: Dispatch, spec: string, parent: RunEntry) => ({
  goal: spec,
  context: row.brief,
  engine: row.engine ?? parent.engineId,
  model: row.model,
  effort: row.effort,
  ...(row.worktree ? { worktree: row.worktree } : {}),
  ...workerSelection(row),
});

export function matchesPlacement(row: Dispatch, member: RunEntry) {
  return validWorkerSelection(row) && sameWorkerSelection(row, recordedSelection(member));
}

export async function recoverChild(
  parent: RunEntry,
  row: Dispatch,
  spec: string,
  verify: () => void,
  requestingWorker?: string,
) {
  if (
    row.workerId ||
    !parent.engineId ||
    !spec ||
    parent.parentRunId ||
    row.parentId !== parent.runId
  )
    return;
  const callId = callFor(row);
  const key = delegationKey(parent.runId, callId);
  const runId = await runIdFor(parent.account, key);
  if (requestingWorker && runId !== requestingWorker) return;
  const member = (await recordedRuns([runId])).get(runId);
  const task = assignment(row, spec, parent);
  if (
    !member ||
    member.conversationId ||
    member.parentRunId !== parent.runId ||
    member.agentId !== parent.agentId ||
    member.account !== parent.account ||
    member.spaceId !== parent.spaceId ||
    member.engineId !== task.engine ||
    !matchesPlacement(row, member) ||
    (task.model && member.modelId !== task.model)
  )
    return;
  verify();
  const follow = await readRunFollow(runId).catch(() => undefined);
  if (
    !follow ||
    !["queued", "running", "waiting", "completed", "failed", "canceled"].includes(follow.state)
  )
    return;
  const taskHash = await delegationHash(parent.spaceId, task);
  verify();
  const roster = await saveChild(parent.account, parent.runId, {
    runId,
    callId,
    taskHash,
    goal: spec,
    engine: member.engineId,
    model: member.modelId,
    effort: task.effort,
    // saveChild only accepts terminal outcomes from the normal follow reader.
    state: "running",
    answer: "",
    error: "",
  });
  verify();
  const child = roster.find((c) => c.runId === runId && c.callId === callId);
  if (child) return { child, follow };
}
