// The launch RPC can succeed just before the parent window loses the reply.
// Recover only an existing native invocation. A prepared run context alone
// does not prove that a process started, and recovery must never launch one.
import { runIdFor } from "@/features/agents/runs/local-run/run_identity";
import { readRunFollow } from "@/features/agents/runs/invocations/invocation_subscription";
import { recordedRuns, type RunEntry } from "@/features/agents/tools/run_contexts";
import {
  delegationHash,
  delegationKey,
  saveChildren,
} from "@/features/agents/tools/delegation_tools";
import type { Dispatch } from "./state";
import {
  workerSelection,
  sameWorkerSelection,
  recordedSelection,
  validWorkerSelection,
} from "./worker_selection";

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

export function matchesPlacement(row: Dispatch, member: RunEntry, parent: RunEntry) {
  return (
    validWorkerSelection(row) &&
    sameWorkerSelection(row, recordedSelection(member)) &&
    (row.repo === undefined || !parent.coordinatorOrigin)
  );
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
  const key = delegationKey(parent.runId, callId, 0);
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
    !matchesPlacement(row, member, parent) ||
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
  const batchHash = await delegationHash(parent.spaceId, row.browser, [task]);
  verify();
  const roster = await saveChildren(parent.account, parent.runId, [
    {
      runId,
      callId,
      taskIndex: 0,
      goal: spec,
      coordinated: true,
      batchHash,
      engine: member.engineId,
      model: member.modelId,
      effort: task.effort,
      // saveChildren only accepts terminal outcomes from the normal follow reader.
      state: "running",
      answer: "",
      error: "",
    },
  ]);
  verify();
  const child = roster.find(
    (c) =>
      c.runId === runId &&
      c.callId === callId &&
      c.taskIndex === 0 &&
      c.coordinated &&
      c.batchHash === batchHash,
  );
  if (child) return { child, follow };
}
