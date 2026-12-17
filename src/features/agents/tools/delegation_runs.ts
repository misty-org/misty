import { aiSurfaceAPI } from "@/features/agents/runs/invocations/api";
import { readRunFollow } from "@/features/agents/runs/invocations/invocation_subscription";
import {
  followLocalRunEvents,
  publishLocalRunEvent,
} from "@/features/agents/runs/local-run/local_run_events";
import type {
  AgentSubagent,
  AiInvocationDeviceContext,
  AiInvocationEvent,
  AiInvocationRequest,
} from "@/features/agents/runs/invocations/invocation_types";
import { invoke } from "@/native/invoke";
import { buildDeviceJob, deviceJobMs, settleDeviceJob } from "./device_job";
import { LocalToolRejected, type LocalToolHandler, type LocalToolRequest } from "./host";
import { loadRunEntry, openedTabs, recordedRuns, type RunEntry } from "./run_contexts";
import { workerRoot } from "./nested_worker_depth";
import {
  selectedWorkerRef,
  validWorkerSelection,
  sameWorkerSelection,
} from "./orchestration/worker_selection";
import { NESTED_WORKER_MAX_DEPTH_DEFAULT } from "@/features/agents/runs/local-run/worker_limits";
import { notebookKey } from "./run-state/notebook";
import type { Child, Task } from "./delegation_tools";
import {
  checkMs,
  delegationHash,
  delegationKey,
  childrenOf,
  clip,
  delegatedPrompt,
  finished,
  holdMs,
  invalid,
  maxAnswer,
  parseTasks,
  saveChildren,
  summaryLength,
  viewLabel,
} from "./delegation_tools";

async function spawnTabs(
  request: LocalToolRequest,
  entry: RunEntry,
  labels: string[],
): Promise<AiInvocationDeviceContext[]> {
  const scope = entry.contexts.find(
    (item) => item.kind === "browser_tab" && item.capabilities.includes("browser.spawn_tabs"),
  );
  if (!scope) return [];
  const taskId = typeof scope.metadata.task_id === "string" ? scope.metadata.task_id : entry.taskId;
  const job = buildDeviceJob({
    entry,
    context: scope,
    callId: request.callId,
    node: "delegate_tabs",
    operation: "browser.spawn_tabs",
    input: {
      scopeId: scope.opaqueRef,
      count: labels.length,
      labels,
      conversationId: entry.conversationId,
    },
    config: { agentId: entry.agentId || "misty-unified", taskId },
    waitMs: deviceJobMs,
  });
  const outcome = await settleDeviceJob(job, request.signal);
  const tabs = outcome.ok ? openedTabs(outcome.output.tabs, scope.deviceId, labels.length) : null;
  if (!tabs)
    throw invalid(
      "Misty could not open browser tabs for the sub-agents. Call agent_delegate with browser false to run them without one.",
    );
  return tabs;
}

async function startChild(
  entry: RunEntry,
  callId: string,
  index: number,
  task: Task,
  tab: AiInvocationDeviceContext | undefined,
  delegationTarget: AiInvocationRequest["delegationTarget"],
  coordinated: boolean,
): Promise<string> {
  const created = await aiSurfaceAPI.createInvocation({
    mode: "drawer",
    surfaceId: "global",
    trigger: "delegated",
    prompt: delegatedPrompt(task, coordinated),
    context: [],
    agentId: entry.agentId,
    spaceId: entry.spaceId,
    delegationTarget,
    executionMode: (entry.executionMode || "user") as "user" | "agent",
    taskId: entry.taskId || undefined,
    windowLabel: entry.windowLabel || undefined,
    collaborationMode: (entry.collaborationMode || undefined) as "act" | "plan" | undefined,
    permissionMode: entry.permissionMode || undefined,
    idempotencyKey: delegationKey(entry.runId, callId, index),
    delegatedFrom: entry.runId,
    parentRunId: entry.runId,
    notebookKey: notebookKey(entry.runId, {
      account: entry.account,
      conversationId: entry.conversationId,
      notebookKey: entry.notebookKey,
    }),
    deviceContexts: tab ? [tab] : [],
  });
  return created.invocationId;
}

async function refresh(child: Child): Promise<Child> {
  return readWorker(child).catch(() => child);
}

async function readWorker(child: Child): Promise<Child> {
  if (finished(child.state)) return child;
  const follow = await readRunFollow(child.runId);
  const said = follow.events.flatMap((event: AiInvocationEvent) =>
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

function resultOf(children: Child[], running: number) {
  const subagents = children.map((child) => {
    const item: Record<string, unknown> = {
      task: child.taskIndex + 1,
      taskId: child.runId,
      ...(child.engine ? { engine: child.engine } : {}),
      ...(child.model ? { model: child.model } : {}),
      ...(child.effort ? { effort: child.effort } : {}),
      goal: child.goal,
      state: child.state,
    };
    const answer = child.answer.trim();
    if (answer) {
      let parsed: unknown;
      if (child.outputSchema) {
        const start = answer.indexOf("{");
        const end = answer.lastIndexOf("}");
        try {
          if (start >= 0 && end > start) parsed = JSON.parse(answer.slice(start, end + 1));
        } catch {
          parsed = undefined;
        }
      }
      if (parsed !== undefined) item.output = parsed;
      else item.answer = clip(answer, maxAnswer);
    }
    if (child.state === "failed" && child.error) item.error = child.error;
    return item;
  });
  return {
    subagents,
    still_running: running,
    contentTrust: "untrusted-subagent-output",
    ...(running > 0
      ? { next: "Some sub-agents are still working. Do other work or call agent_wait." }
      : {}),
  };
}

function publishChildren(parent: string, children: Child[]) {
  const shown: AgentSubagent[] = children.map((child) => ({
    invocationId: child.runId,
    taskId: child.runId,
    ...(child.engine ? { engine: child.engine } : {}),
    ...(child.model ? { model: child.model } : {}),
    ...(child.effort ? { effort: child.effort } : {}),
    goal: clip(child.goal, 300),
    state: child.state,
    ...(finished(child.state) && child.answer
      ? { summary: clip(child.answer.split(/\s+/).filter(Boolean).join(" "), summaryLength) }
      : {}),
  }));
  publishLocalRunEvent(parent, {
    id: `${parent}:delegation:${crypto.randomUUID()}`,
    type: "delegation.updated",
    delegation: { children: shown },
  });
}

async function awaitChildren(request: LocalToolRequest, entry: RunEntry, callId: string) {
  const deadline = Date.now() + holdMs;
  let last = "";
  for (;;) {
    const updates = await Promise.all((await childrenOf(entry.account, entry.runId)).map(refresh));
    const all = await saveChildren(entry.account, entry.runId, updates);
    const signature = all.map((child) => `${child.runId}:${child.state}`).join(",");
    if (signature !== last) {
      last = signature;
      publishChildren(entry.runId, all);
    }
    const children = callId ? all.filter((child) => child.callId === callId) : all;
    const running = children.filter((child) => !finished(child.state)).length;
    if (!running || Date.now() > deadline || request.signal.aborted)
      return resultOf(children, running);
    await waitForChange(children, request.signal);
  }
}

function waitForChange(children: Child[], signal: AbortSignal) {
  return new Promise<void>((done) => {
    const stops: (() => void)[] = [];
    const finish = () => {
      clearTimeout(timer);
      signal.removeEventListener("abort", finish);
      stops.forEach((stop) => stop());
      done();
    };
    const timer = setTimeout(finish, checkMs);
    signal.addEventListener("abort", finish, { once: true });
    for (const child of children)
      stops.push(
        followLocalRunEvents(child.runId, (event) => {
          if (event.type.startsWith("invocation.")) finish();
        }),
      );
  });
}

async function entryOf(request: LocalToolRequest): Promise<RunEntry> {
  const entry = await loadRunEntry(request.runId);
  if (!entry)
    throw new LocalToolRejected(
      "run_context_unknown",
      "This device has no record of what this run may use, so nothing was done.",
    );
  return entry;
}

const launches = new Map<string, Promise<void>>();
const pending = new Set<{ account: string; parent: string; stop: AbortController }>();

// Serialize just one tool call's launches, never its wait or unrelated calls.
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

async function targetsFor(
  entry: RunEntry,
  tasks: Task[],
): Promise<AiInvocationRequest["delegationTarget"][]> {
  const explicit = (task: Task) =>
    task.engine !== undefined ||
    task.model !== undefined ||
    task.effort !== undefined ||
    selectedWorkerRef(task);
  if (!tasks.some(explicit)) return [];
  const { resolveDelegationTargets, assertDelegationScope } =
    await import("@/features/agents/runs/local-run/delegation_target");
  const root = await workerRoot(entry);
  const origin = root.coordinatorOrigin;
  let verifyOrigin = () => {};
  if (origin) {
    const { currentCoordinator, onlineCoordinator } =
      await import("@/features/agents/runs/local-run/channel_coordinator");
    if (
      origin.account !== entry.account ||
      origin.space !== entry.spaceId ||
      origin.windowLabel !== entry.windowLabel ||
      origin.thread !== root.conversationId ||
      origin.agent !== entry.agentId ||
      !(await onlineCoordinator(origin))
    )
      throw invalid("The local coordinator is no longer available on this computer.");
    verifyOrigin = () => {
      if (!currentCoordinator(origin)) throw invalid("Return to the original account and Space.");
    };
  }
  const targets = await resolveDelegationTargets(entry, tasks);
  return tasks.map((task, index) => {
    const target = targets[index];
    if (!explicit(task)) return undefined;
    if (
      !target ||
      target.owner !== entry.account ||
      target.spaceId !== entry.spaceId ||
      target.parentRunId !== entry.runId ||
      target.engine !== (task.engine ?? entry.engineId) ||
      (task.model !== undefined && task.model !== target.model) ||
      task.effort !== target.effort ||
      !sameWorkerSelection(task, target)
    )
      throw invalid("The selected delegation target is unavailable.");
    return {
      ...target,
      verify: () => {
        assertDelegationScope(target);
        verifyOrigin();
      },
    };
  });
}

async function startBatch(
  request: LocalToolRequest,
  entry: RunEntry,
  callId: string,
  tasks: Task[],
  browser: boolean,
  coordinated: boolean,
) {
  const batchHash = await delegationHash(entry.spaceId, browser, tasks);
  const existing = (await childrenOf(entry.account, entry.runId)).filter(
    (child) => child.callId === callId,
  );
  for (const child of existing) {
    const task = tasks[child.taskIndex];
    // Older ledgers predate per-child saves and only contained complete calls.
    if (
      !task ||
      !!child.coordinated !== coordinated ||
      (child.batchHash
        ? child.batchHash !== batchHash
        : existing.length !== tasks.length ||
          child.goal !== task.goal ||
          task.engine ||
          task.model ||
          task.effort ||
          task.worktree)
    )
      throw invalid("The delegate call changed. Start a new call for different tasks.");
  }
  const missing = Array.from(tasks.entries()).filter(
    ([index]) => !existing.some((child) => child.taskIndex === index),
  );
  if (!missing.length) return;
  request.signal.throwIfAborted();
  const targets = await targetsFor(entry, tasks);
  request.signal.throwIfAborted();
  const tabs = browser
    ? await spawnTabs(
        request,
        entry,
        missing.map(([, task]) => viewLabel(task.goal)),
      )
    : [];
  for (const [offset, [index, task]] of missing.entries()) {
    request.signal.throwIfAborted();
    const target = targets[index];
    // Resolving the CLI and its models can outlive an assignment.
    if (entry.parentRunId) {
      await workerRoot(entry);
      request.signal.throwIfAborted();
    }
    target?.verify();
    const runId = await startChild(entry, callId, index, task, tabs[offset], target, coordinated);
    const child: Child = {
      callId,
      taskIndex: index,
      batchHash,
      coordinated: coordinated || undefined,
      goal: task.goal,
      outputSchema: task.output_schema,
      engine: target?.engine,
      model: target?.model,
      effort: target?.effort,
      runId,
      state: "running",
      answer: "",
      error: "",
    };
    let all: Child[];
    try {
      all = await saveChildren(entry.account, entry.runId, [child]);
    } catch (error) {
      // A lost acknowledgement can follow a successful write. Only cancel
      // the new child if the ledger really does not know about it.
      all = await childrenOf(entry.account, entry.runId).catch(() => []);
      if (!all.some((saved) => saved.runId === runId)) {
        await invoke("agent_run_cancel", { runId });
        throw error;
      }
    }
    publishChildren(entry.runId, all);
    // The parent can end while createInvocation is in flight, before its
    // cancellation scan could have seen this child in the ledger.
    if (request.signal.aborted) {
      await invoke("agent_run_cancel", { runId });
      request.signal.throwIfAborted();
    }
  }
}

// Orca's worker-start returns once the assignment is durable. The original
// agent.delegate path continues to wait for this exact batch.
export async function launchDelegation(request: LocalToolRequest, coordinated = false) {
  const entry = await entryOf(request);
  // Older hosts cannot attest to the per-launch approval. Never accept
  // this from the tool's input, even when the caller knows the parent ID.
  if ((request.nestedParent || entry.parentRunId) && request.nestedParent !== entry.parentRunId)
    throw invalid("Sub-agents can't start helpers without approval from the local host.");
  const { tasks: requested, browser } = parseTasks(request.input);
  if (
    request.input.repo !== undefined ||
    request.input.baseBranch !== undefined ||
    requested.some(
      (task) =>
        selectedWorkerRef(task) &&
        (!coordinated ||
          !!entry.parentRunId ||
          request.input.browser !== false ||
          !validWorkerSelection(task) ||
          (task.repo !== undefined && !!entry.coordinatorOrigin)),
    )
  )
    throw invalid(
      "Choose a detached local worker without a browser. Another repository requires a private, non-channel coordinator and a top-level checkout.",
    );
  if (
    entry.parentRunId &&
    (coordinated ||
      request.input.browser !== false ||
      !entry.engineId ||
      requested.some((task) => task.worktree !== undefined))
  )
    throw invalid(
      "Sub-agents can't start helpers without a local engine, browser false and the same workspace.",
    );
  const tasks = entry.parentRunId
    ? requested.map((task) => ({ ...task, engine: task.engine ?? entry.engineId }))
    : requested;
  if (
    tasks.some(
      (t) =>
        t.worktree !== undefined &&
        (!coordinated ||
          (t.worktree !== "new-child" && t.worktree !== "new-top-level") ||
          !t.engine ||
          browser ||
          !entry.conversationId),
    )
  )
    throw invalid("Use a local coordinator thread with a linked worktree and browser disabled.");
  const callId = request.callId.trim();
  if (!callId || callId.length > 200) throw invalid("The tool arguments are invalid.");
  const key = "misty:delegate:" + JSON.stringify([entry.account, entry.runId, callId]);
  request.signal.throwIfAborted();
  const batch = { account: entry.account, parent: entry.runId, stop: new AbortController() };
  const abort = () => batch.stop.abort();
  pending.add(batch);
  request.signal.addEventListener("abort", abort, { once: true });
  try {
    await withLaunchLock(key, () =>
      startBatch(
        { ...request, signal: batch.stop.signal },
        entry,
        callId,
        tasks,
        browser,
        coordinated,
      ),
    );
  } finally {
    pending.delete(batch);
    request.signal.removeEventListener("abort", abort);
  }
  return { entry, callId };
}

const delegate: LocalToolHandler = async (request) => {
  const { entry, callId } = await launchDelegation(request);
  return awaitChildren(request, entry, callId);
};

const wait: LocalToolHandler = async (request) => {
  const entry = await entryOf(request);
  const known = await childrenOf(entry.account, entry.runId);
  const { taskId } = request.input;
  if (taskId !== undefined) {
    const child = known.find((item) => item.runId === taskId);
    if (!child || typeof taskId !== "string" || !taskId.trim())
      throw invalid("No such sub-agent belongs to this task.");
    const all = await saveChildren(entry.account, entry.runId, [await refresh(child)]);
    const selected = all.find((item) => item.runId === taskId)!;
    publishChildren(entry.runId, all);
    return resultOf([selected], finished(selected.state) ? 0 : 1);
  }
  if (!known.length) throw invalid("this task has no sub-agents; start them with agent_delegate");
  return awaitChildren(request, entry, "");
};

// Adapted from Orca worker-dock-stop-check.ts and stop-orchestration-worker.ts
// (MIT, Lovecast Inc.). Refresh the dispatch after confirmation. A stop request
// that returned successfully does not prove the worker actually stopped.
export async function delegatedWorker(
  parentId: string,
  taskId: string,
  options: { conversationId?: string; stop?: boolean; signal?: AbortSignal },
) {
  const denied = () => invalid("This task is no longer available to this parent.");
  if (!parentId || !taskId || parentId === taskId) throw denied();
  const { assertDelegationScope } =
    await import("@/features/agents/runs/local-run/delegation_target");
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
    (options.conversationId !== undefined &&
      (!options.conversationId || parent.conversationId !== options.conversationId)) ||
    (options.conversationId === undefined && parent.collaborationMode === "plan")
  )
    throw denied();
  const verify = () => {
    options.signal?.throwIfAborted();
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
  if (options.stop && !finished(worker.state)) {
    const latest = await current();
    if (
      latest.callId !== record.callId ||
      latest.taskIndex !== record.taskIndex ||
      latest.batchHash !== record.batchHash
    )
      throw denied();
    if (finished(latest.state)) worker = latest;
    else {
      if (!["running", "waiting", "queued"].includes(worker.state)) throw denied();
      // Tool approval may outlast the parent. Person controls can still
      // close a remaining child after its parent stops listening.
      if (
        options.conversationId === undefined &&
        (await readRunFollow(parentId)).state !== "running"
      )
        throw denied();
      verify();
      await invoke("agent_run_cancel", { runId: taskId });
      await cancelSubAgentsOf(taskId, parent.account);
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
  const all = await saveChildren(parent.account, parentId, [worker]);
  verify();
  const result = all.find((row) => row.runId === taskId);
  if (!result || result.state === "missing") throw denied();
  if (options.stop || result.state !== record.state) publishChildren(parentId, all);
  return {
    taskId,
    state: result.state,
    answer: result.answer,
    error: result.error,
    outcome:
      result.state === "canceled" ? "stopped" : finished(result.state) ? "settled" : "running",
  };
}

const stopTask: LocalToolHandler = async ({ input, runId, signal }) => {
  if (Object.keys(input).length !== 1 || typeof input.taskId !== "string" || !input.taskId.trim())
    throw invalid("Provide one delegated taskId.");
  const { taskId, state, outcome } = await delegatedWorker(runId, input.taskId, {
    stop: true,
    signal,
  });
  return { taskId, state, outcome: outcome === "running" ? "unconfirmed" : outcome };
};

export const delegationTools: Record<string, LocalToolHandler> = {
  "agent.delegate": delegate,
  "agent.wait": wait,
  "agent.stop": stopTask,
};

// An explicit Stop (or failed parent) cancels the full tree. A successful
// coordinator turn can return while its separately dispatched workers finish.
export async function cancelSubAgentsOf(
  parent: string,
  account?: string,
  completed = false,
): Promise<void> {
  const owner = account ?? (await loadRunEntry(parent))?.account;
  if (!owner) return;
  const seen = new Set([parent]);
  const stopChildren = async (parentId: string, depth: number): Promise<void> => {
    for (const batch of pending)
      if (batch.parent === parentId && batch.account === owner) batch.stop.abort();
    if (depth >= NESTED_WORKER_MAX_DEPTH_DEFAULT) return;
    const children = (await childrenOf(owner, parentId)).filter(
      (child) => !finished(child.state) && !(completed && depth === 0 && child.coordinated),
    );
    if (!children.length) return;
    const records = await recordedRuns([parentId, ...children.map((child) => child.runId)]);
    const source = records.get(parentId);
    if (source && source.account !== owner) return;
    await Promise.allSettled(
      children.map(async ({ runId }) => {
        if (seen.has(runId)) return;
        const entry = records.get(runId);
        if (
          entry &&
          (entry.parentRunId !== parentId ||
            entry.account !== owner ||
            (source && (source.spaceId !== entry.spaceId || source.agentId !== entry.agentId)))
        )
          return;
        // Legacy flat assignments may predate run records. Never recurse
        // through an unverified edge or accept one below a direct assignment.
        if (depth > 0 && (!source || !entry)) return;
        seen.add(runId);
        await Promise.allSettled([
          invoke("agent_run_cancel", { runId }),
          ...(entry && source ? [stopChildren(runId, depth + 1)] : []),
        ]);
      }),
    );
  };
  await stopChildren(parent, 0);
}
