// Starts, reads and stops the helpers a coordinator asks for. A helper can't start its own.
import { aiSurfaceAPI } from "@features/agents/runs/invocations/api";
import { readRunFollow } from "@features/agents/runs/invocations/invocationSubscription";
import {
  assertDelegationScope,
  resolveDelegationTarget,
  type DelegationTarget,
} from "@features/agents/runs/local-run/delegationTarget";
import { invoke } from "@api/native/invoke";
import { LocalToolRejected } from "./host";
import { loadRunEntry, recordedRuns, type RunEntry } from "./runContexts";
import { validWorkerSelection, sameWorkerSelection } from "./orchestration/workerSelection";
import {
  checkTask,
  childrenOf,
  delegatedPrompt,
  delegationHash,
  delegationKey,
  finished,
  invalid,
  saveChild,
  type Child,
  type Task,
} from "./delegationTools";

async function startChild(
  entry: RunEntry,
  callId: string,
  task: Task,
  target: DelegationTarget,
): Promise<string> {
  const created = await aiSurfaceAPI.createInvocation({
    mode: "drawer",
    surfaceId: "global",
    trigger: "delegated",
    prompt: delegatedPrompt(task),
    agentId: entry.agentId,
    spaceId: entry.spaceId,
    delegationTarget: { ...target, verify: () => assertDelegationScope(target) },
    executionMode: (entry.executionMode || "user") as "user" | "agent",
    taskId: entry.taskId || undefined,
    windowLabel: entry.windowLabel || undefined,
    collaborationMode: (entry.collaborationMode || undefined) as "act" | "plan" | undefined,
    permissionMode: entry.permissionMode || undefined,
    idempotencyKey: delegationKey(entry.runId, callId),
    delegatedFrom: entry.runId,
    parentRunId: entry.runId,
  });
  return created.invocationId;
}

async function readWorker(child: Child): Promise<Child> {
  if (finished(child.state)) return child;
  const follow = await readRunFollow(child.runId);
  const said = follow.events.flatMap((event) =>
    event.type === "assistant.message" ? [event.text] : [],
  );
  const failed = follow.events.find((event) => event.type === "invocation.failed");
  return {
    ...child,
    state: follow.state,
    answer: said[said.length - 1] ?? child.answer,
    error: failed?.type === "invocation.failed" ? failed.error : child.error,
  };
}

const launches = new Map<string, Promise<void>>();
const pending = new Set<{ account: string; parent: string; stop: AbortController }>();

// Serialize just one tool call's launches, never unrelated calls.
// The stable child idempotency key remains the native replay boundary.
async function withLaunchLock(key: string, launch: () => Promise<void>) {
  if (typeof navigator !== "undefined" && navigator.locks)
    return navigator.locks.request(key, launch);
  const previous = launches.get(key) ?? Promise.resolve();
  const next = previous.catch(() => undefined).then(launch);
  launches.set(key, next);
  try {
    await next;
  } finally {
    if (launches.get(key) === next) launches.delete(key);
  }
}

async function targetFor(entry: RunEntry, task: Task): Promise<DelegationTarget> {
  const target = await resolveDelegationTarget(entry, task);
  if (
    target.owner !== entry.account ||
    target.spaceId !== entry.spaceId ||
    target.parentRunId !== entry.runId ||
    target.engine !== (task.engine ?? entry.engineId) ||
    (task.model !== undefined && task.model !== target.model) ||
    task.effort !== target.effort ||
    !sameWorkerSelection(task, target)
  )
    throw invalid("The selected delegation target is unavailable.");
  return target;
}

async function startOnce(entry: RunEntry, callId: string, task: Task, signal: AbortSignal) {
  const taskHash = await delegationHash(entry.spaceId, task);
  const existing = (await childrenOf(entry.account, entry.runId)).find(
    (child) => child.callId === callId,
  );
  if (existing) {
    if (existing.taskHash !== taskHash)
      throw invalid("The delegate call changed. Start a new call for different tasks.");
    return;
  }
  signal.throwIfAborted();
  const target = await targetFor(entry, task);
  signal.throwIfAborted();
  // Resolving the CLI and its models can outlive an assignment.
  assertDelegationScope(target);
  const runId = await startChild(entry, callId, task, target);
  try {
    await saveChild(entry.account, entry.runId, {
      callId,
      taskHash,
      goal: task.goal,
      engine: target.engine,
      model: target.model,
      effort: target.effort,
      runId,
      state: "running",
      answer: "",
      error: "",
    });
  } catch (error) {
    // A lost acknowledgement can follow a successful write. Only cancel
    // the new child if the ledger really does not know about it.
    const saved = await childrenOf(entry.account, entry.runId).catch(() => []);
    if (!saved.some((child) => child.runId === runId)) {
      await invoke("agent_run_cancel", { runId });
      throw error;
    }
  }
  // The parent can end while createInvocation is in flight, before its
  // cancellation scan could have seen this child in the ledger.
  if (signal.aborted) {
    await invoke("agent_run_cancel", { runId });
    signal.throwIfAborted();
  }
}

// Returns once the assignment is durable, and doesn't wait for the worker.
export async function launchDelegation(
  request: { runId: string; callId: string; signal: AbortSignal },
  task: Task,
): Promise<void> {
  const entry = await loadRunEntry(request.runId);
  if (!entry)
    throw new LocalToolRejected(
      "run_context_unknown",
      "This device has no record of what this run may use, so nothing was done.",
    );
  if (entry.parentRunId) throw invalid("Sub-agents can't start helpers.");
  if (!validWorkerSelection(task))
    throw invalid(
      "Choose a detached local worker. Another repository requires a private, non-channel coordinator and a top-level checkout.",
    );
  if (task.worktree !== undefined && (!task.engine || !entry.conversationId))
    throw invalid("Use a local coordinator thread with a linked worktree.");
  checkTask(task);
  const callId = request.callId.trim();
  if (!callId || callId.length > 200) throw invalid("The tool arguments are invalid.");
  const key = "misty:delegate:" + JSON.stringify([entry.account, entry.runId, callId]);
  request.signal.throwIfAborted();
  const launch = { account: entry.account, parent: entry.runId, stop: new AbortController() };
  const abort = () => launch.stop.abort();
  pending.add(launch);
  request.signal.addEventListener("abort", abort, { once: true });
  try {
    await withLaunchLock(key, () => startOnce(entry, callId, task, launch.stop.signal));
  } finally {
    pending.delete(launch);
    request.signal.removeEventListener("abort", abort);
  }
}

// Refresh the dispatch after confirmation. A stop request that returned successfully does not
// prove the worker actually stopped.
export async function stopWorker(parentId: string, taskId: string, signal: AbortSignal) {
  const denied = () => invalid("This task is no longer available to this parent.");
  if (!parentId || !taskId || parentId === taskId) throw denied();
  const [parent, child] = await Promise.all([loadRunEntry(parentId), loadRunEntry(taskId)]);
  if (
    !parent ||
    parent.runId !== parentId ||
    parent.parentRunId ||
    !child ||
    child.runId !== taskId ||
    child.parentRunId !== parentId ||
    parent.agentId !== child.agentId ||
    parent.account !== child.account ||
    parent.spaceId !== child.spaceId ||
    parent.collaborationMode === "plan"
  )
    throw denied();
  const verify = () => {
    signal.throwIfAborted();
    assertDelegationScope({
      owner: parent.account,
      spaceId: parent.spaceId,
      parentRunId: parentId,
    });
  };
  const current = async () => {
    const matches = (await childrenOf(parent.account, parentId)).filter(
      (row) => row.runId === taskId,
    );
    verify();
    if (matches.length !== 1) throw denied();
    return matches[0]!;
  };
  verify();
  const record = await current();
  let worker = await readWorker(record);
  verify();
  if (!finished(worker.state)) {
    const latest = await current();
    if (latest.callId !== record.callId || latest.taskHash !== record.taskHash) throw denied();
    if (finished(latest.state)) worker = latest;
    else {
      if (!["running", "waiting", "queued"].includes(worker.state)) throw denied();
      // Tool approval may outlast the parent.
      if ((await readRunFollow(parentId)).state !== "running") throw denied();
      verify();
      await invoke("agent_run_cancel", { runId: taskId });
      for (const delay of [0, 150, 400]) {
        if (delay) await new Promise((resolve) => setTimeout(resolve, delay));
        verify();
        worker = await readWorker(worker);
        if (finished(worker.state)) break;
      }
    }
  }
  verify();
  if (worker.state === "missing") throw denied();
  const all = await saveChild(parent.account, parentId, worker);
  verify();
  const result = all.find((row) => row.runId === taskId);
  if (!result || result.state === "missing") throw denied();
  return {
    taskId,
    state: result.state,
    answer: result.answer,
    error: result.error,
    outcome:
      result.state === "canceled" ? "stopped" : finished(result.state) ? "settled" : "running",
  };
}

// An explicit Stop (or failed parent) cancels its helpers. A successful
// coordinator turn can return while its separately dispatched workers finish.
export async function cancelSubAgentsOf(parent: string, completed = false): Promise<void> {
  for (const launch of pending) if (launch.parent === parent) launch.stop.abort();
  if (completed) return;
  const owner = (await loadRunEntry(parent))?.account;
  if (!owner) return;
  const children = (await childrenOf(owner, parent)).filter((child) => !finished(child.state));
  if (!children.length) return;
  const records = await recordedRuns([parent, ...children.map((child) => child.runId)]);
  const source = records.get(parent);
  await Promise.allSettled(
    children.map(async ({ runId }) => {
      const entry = records.get(runId);
      if (
        entry &&
        (entry.parentRunId !== parent ||
          entry.account !== owner ||
          (source && (source.spaceId !== entry.spaceId || source.agentId !== entry.agentId)))
      )
        return;
      await invoke("agent_run_cancel", { runId });
    }),
  );
}
