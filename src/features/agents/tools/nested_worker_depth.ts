// Orca shared/orchestration/workers/nested-worker-depth.ts, 298e0587.
// MIT © 2026 Lovecast Inc. Count edges from the root, never a worker-supplied depth.
import { childrenOf, invalid } from "./delegation_tools";
import { loadRunEntry, type RunEntry } from "./run_contexts";

import {
  ROOT_DISPATCH_DEPTH,
  resolveNestedWorkerMaxDepth,
} from "@/features/agents/runs/local-run/worker_limits";

export function nestedWorkerDepthExceededMessage(childDepth: number, maxDepth: number) {
  return (
    `Workers can nest at most ${maxDepth} ${maxDepth === 1 ? "level" : "levels"} deep, so this worker can't start another ` +
    `(depth ${childDepth}). Finish this task here.`
  );
}

export async function workerRoot(entry: RunEntry) {
  if (!entry.parentRunId) return entry;
  const refused = () =>
    invalid("Sub-agents can't start helpers outside a verified local assignment.");
  if (!entry.engineId || !entry.account || !entry.agentId || entry.collaborationMode === "plan")
    throw refused();
  let current = entry;
  const seen = new Set([entry.runId]);
  let depth = ROOT_DISPATCH_DEPTH;
  let limit = resolveNestedWorkerMaxDepth(entry.nestedWorkerMaxDepth);
  while (current.parentRunId) {
    ++depth;
    if (depth >= limit) throw invalid(nestedWorkerDepthExceededMessage(depth + 1, limit));
    if (current.workerWorktree || seen.has(current.parentRunId)) throw refused();
    const parent = await loadRunEntry(current.parentRunId);
    if (
      !parent ||
      !parent.engineId ||
      parent.runId !== current.parentRunId ||
      parent.account !== entry.account ||
      parent.spaceId !== entry.spaceId ||
      parent.agentId !== entry.agentId ||
      parent.windowLabel !== entry.windowLabel ||
      parent.permissionMode !== entry.permissionMode ||
      parent.taskId !== entry.taskId ||
      parent.collaborationMode === "plan" ||
      parent.workerWorktree
    )
      throw refused();
    // Newer worker settings must never raise the original coordinator's ceiling.
    limit = Math.min(limit, resolveNestedWorkerMaxDepth(parent.nestedWorkerMaxDepth));
    if (depth >= limit) throw invalid(nestedWorkerDepthExceededMessage(depth + 1, limit));
    const rows = (await childrenOf(entry.account, parent.runId)).filter(
      (row) => row.runId === current.runId,
    );
    const edge = rows[0];
    if (
      rows.length !== 1 ||
      !edge?.batchHash ||
      !["running", "waiting", "queued"].includes(edge.state) ||
      (edge.engine && edge.engine !== current.engineId)
    )
      throw refused();
    seen.add(parent.runId);
    current = parent;
  }
  return current;
}
