// Adapted from Orca worker-dock-{result,acknowledgment}.ts at 298e0587.
// MIT © 2026 Lovecast Inc. See NOTICE.
import { deny, unsettled, type Dispatch, type Run } from "./state";

export interface WorkerReview {
  acknowledged: boolean;
  settlements: { run: string; dispatchId: string; settlement: string }[];
  verify?: () => void;
}

// The launch and terminal outcome are immutable for one dispatch. A follow-up
// has a new dispatch even if the coordinator reuses the task or label.
function terminal(run: string, row: Dispatch) {
  if (!row.workerId || row.released || unsettled(row)) return;
  let state: "failed" | "unexpected" | "stopped" | "succeeded";
  if (row.abandoned) state = "unexpected";
  else if (row.state === "canceled" && row.status === "failed") state = "stopped";
  else if (row.state === "failed" && row.status === "failed") state = "failed";
  else if (row.state === "completed" && row.status === "completed") state = "succeeded";
  else return;
  const settlement = JSON.stringify([
    run,
    row.id,
    row.parentId,
    row.workerId,
    row.createdAt,
    row.state,
    state,
  ]);
  return {
    run,
    dispatchId: row.id,
    state,
    settlement,
    acknowledged: row.dockReview === settlement,
  };
}

export function workerResults(run: string, tasks: Run["tasks"], dispatches: Dispatch[]) {
  const names = new Map(tasks.map((task) => [task.id, task.displayName]));
  return dispatches.flatMap((row) => {
    const result = terminal(run, row);
    if (!result) return [];
    return [
      {
        ...result,
        title: names.get(row.task) || "Worker",
        engine: row.engine,
        model: row.model,
        worktree: row.worktree,
        createdAt: row.createdAt,
        message: row.transcript?.messages.at(-1) || row.answer,
        reason: row.state === "failed" ? row.error : undefined,
        partial: !!row.transcript?.omitted || !!row.answer?.endsWith("…"),
      },
    ];
  });
}

// Called inside the coordinator document CAS. Clear only a captured set of
// failed or abandoned assignments, without changing tools, inboxes or outcomes.
export function reviewWorkers(runs: Run[], review: WorkerReview) {
  review.verify?.();
  if (
    !review.settlements.length ||
    review.settlements.length > 1000 ||
    typeof review.acknowledged !== "boolean"
  )
    throw deny("Choose up to 1,000 worker results.");
  const selected = new Map<string, Map<string, Dispatch>>();
  const targets = review.settlements.map(({ run, dispatchId, settlement }) => {
    if (!selected.has(run)) {
      const entry = runs.find((item) => item.id === run);
      if (!entry) throw deny("This run changed. Reopen Tasks.");
      selected.set(run, new Map(entry.dispatches.map((d) => [d.id, d])));
    }
    const row = selected.get(run)?.get(dispatchId);
    const value = row && terminal(run, row);
    if (
      !row ||
      !value ||
      value.settlement !== settlement ||
      !(value.state === "failed" || value.state === "unexpected")
    )
      throw deny("This worker result changed. Reopen Tasks.");
    selected.get(run)?.delete(dispatchId);
    return { row, settlement };
  });
  for (const { row, settlement } of targets) {
    if (review.acknowledged) row.dockReview = settlement;
    else delete row.dockReview;
  }
}
