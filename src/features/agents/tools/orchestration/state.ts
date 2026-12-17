// Adapted from Orca src/main/runtime/orchestration/db/{tasks,decision-gates,dispatch-context,
// lifecycle-transition,orchestration-records}. MIT, Lovecast Inc. One local document swap
// replaces the SQLite savepoint. Never perform a launch, stop or delivery inside the callback.
import { followUpPlan, quotedPreviousAnswer } from "./worker_follow_up";
import type { WorkerArchive } from "./worker_output";
import type { Command, MessageType, TaskStatus, WorkerPlacement } from "./contract";
import { workerSelection, type WorkerSelection } from "./worker_selection";
import { buildOrchestrationTaskDisplayMetadata } from "./orchestration_task_display";
import { abbreviateOrchestrationTasks } from "./orchestration_task_summary";
import { describeMutationRequestState } from "./orchestration_mutation_request";
import { LocalToolRejected } from "@/features/agents/tools/host";

export interface Task {
  id: string;
  spec: string;
  taskTitle: string;
  displayName: string;
  deps: string[];
  status: TaskStatus;
  parent?: string;
  result?: string;
  dispatch?: string;
}
export interface Dispatch extends WorkerSelection {
  id: string;
  task: string;
  parentId: string;
  workerId?: string;
  followUpOf?: string;
  nextDispatch?: string;
  engine?: string;
  model?: string;
  effort?: string;
  status: "pending" | "dispatched" | "completed" | "failed";
  brief: string;
  createdAt: string;
  transcript?: WorkerArchive;
  answer?: string;
  error?: string;
  state?: string;
  browser: boolean;
  worktree?: WorkerPlacement;
  keepOpen?: boolean;
  abandoned?: boolean;
  released?: boolean;
  dockReview?: string;
  prompts?: string[];
  advice?: { prompt: string; choice: "approve" | "deny"; reason: string };
}
interface Gate {
  id: string;
  task: string;
  question: string;
  options: string[];
  status: "pending" | "resolved";
  resolution?: string;
}
interface Note {
  id: string;
  type: MessageType;
  deliveryId?: string;
  from: string;
  to: string;
  body: string;
  priority: string;
  createdAt: string;
  read?: boolean;
  replyTo?: string;
  answeredBy?: string;
  outcome?: "completed" | "failed" | "canceled";
  expires?: number;
}
export interface Run {
  id: string;
  objective: string;
  createdAt: string;
  tasks: Task[];
  gates: Gate[];
  dispatches: Dispatch[];
  messages: Note[];
}
export interface Receipt {
  requestId: string;
  actor: string;
  method: Command["action"];
  fingerprint: string;
  run?: string;
  dispatch?: string;
  createdAt: string;
  updatedAt: string;
  state: "pending" | "completed";
  receipt?: Record<string, unknown>;
}
export interface Ledger {
  version: 1;
  current?: string;
  runs: Run[];
  requests: Receipt[];
}
export const empty = (): Ledger => ({ version: 1, runs: [], requests: [] });
export const deny = (message: string) => new LocalToolRejected("invalid_request", message);
const key = (type: string) => type + "_" + crypto.randomUUID();
function find<T extends { id: string }>(rows: T[], id: string | undefined): T {
  const item = rows.find((row) => row.id === id);
  if (!item) throw deny("No matching item in this run. Check run-current or run-list.");
  return item;
}
export const active = (row: Dispatch) => row.status === "pending" || row.status === "dispatched";
export const unsettled = (row: Dispatch) =>
  active(row) ||
  (!!row.abandoned && !["completed", "failed", "canceled"].includes(row.state ?? ""));
function available(run: Run, task: Task) {
  return task.deps.every((id) => find(run.tasks, id).status === "completed");
}
function held(run: Run, id: string) {
  return run.gates.some((gate) => gate.task === id && gate.status === "pending");
}
function readyTasks(run: Run) {
  for (const task of run.tasks) {
    if (task.status === "pending" || task.status === "ready")
      task.status = available(run, task) ? "ready" : "pending";
  }
}
function idle(run: Run, id: string) {
  if (run.dispatches.some((d) => d.task === id && unsettled(d)))
    throw deny("Stop or settle the active worker first.");
}
export function resolveGate(run: Run, id: string, resolution: string) {
  const gate = find(run.gates, id);
  if (gate.status === "resolved") {
    if (gate.resolution !== resolution) throw deny("This decision already has a different answer.");
    return gate;
  }
  gate.status = "resolved";
  gate.resolution = resolution;
  const task = find(run.tasks, gate.task);
  if (task.status === "blocked" && !held(run, task.id))
    task.status = available(run, task) ? "ready" : "pending";
  return gate;
}
function addRun(state: Ledger, objective: string): Run {
  const run: Run = {
    id: key("run"),
    objective,
    createdAt: new Date().toISOString(),
    tasks: [],
    gates: [],
    dispatches: [],
    messages: [],
  };
  state.runs.unshift(run);
  state.current = run.id;
  return run;
}
export function summary(run: Run) {
  return {
    id: run.id,
    objective: run.objective,
    createdAt: run.createdAt,
    tasks: run.tasks.length,
    ready: run.tasks.filter((t) => t.status === "ready").length,
    active: run.dispatches.filter(unsettled).length,
    completed: run.tasks.filter((t) => t.status === "completed").length,
    pendingGates: run.gates.filter((g) => g.status === "pending").length,
  };
}
function createTask(run: Run, input: Extract<Command, { action: "task-create" | "worker-start" }>) {
  const parent = "parent" in input ? input.parent : undefined;
  if (parent) find(run.tasks, parent);
  const deps = [...new Set(("deps" in input && input.deps) || [])];
  deps.forEach((id) => find(run.tasks, id));
  const task: Task = {
    id: key("task"),
    spec: input.spec,
    ...buildOrchestrationTaskDisplayMetadata(input),
    parent,
    deps,
    status: deps.every((id) => find(run.tasks, id).status === "completed") ? "ready" : "pending",
  };
  run.tasks.push(task);
  return task;
}
export function settle(run: Run, row: Dispatch, state: string, answer?: string, error?: string) {
  if (!active(row)) return;
  const task = find(run.tasks, row.task);
  if (task.dispatch !== row.id || task.status !== "dispatched")
    throw deny("This dispatch no longer owns the task.");
  row.state = state;
  if (answer) row.answer = answer;
  if (error) row.error = error;
  if (!["completed", "failed", "canceled"].includes(state)) return;
  row.status = state === "completed" ? "completed" : "failed";
  task.status = row.status;
  task.result = state === "completed" ? answer : error || state;
  // Only a confirmed native outcome creates an authoritative completion notice.
  // Active-to-terminal transition and the inbox insert use one document swap.
  if (row.workerId)
    run.messages.push({
      id: key("message"),
      type: "worker_done",
      from: row.id,
      to: "coordinator",
      priority: "normal",
      outcome: state === "completed" ? "completed" : state === "canceled" ? "canceled" : "failed",
      body: "Worker " + row.id + " " + state + ". Read the result with worker-read.",
      createdAt: new Date().toISOString(),
    });
  readyTasks(run);
}
export function workerInfo({
  dockReview: _dockReview,
  transcript: _transcript,
  brief: _brief,
  answer: _answer,
  error: _error,
  ...row
}: Dispatch) {
  return row;
}
export function requested(state: Ledger, actor: string, id: string) {
  return state.requests.find((r) => r.actor === actor && r.requestId === id);
}
function lookup(state: Ledger, actor: string, requestId: string) {
  const r = requested(state, actor, requestId);
  const result = {
    requestId,
    state: r?.state ?? ("absent" as const),
    method: r?.method,
    createdAt: r?.createdAt,
    updatedAt: r?.updatedAt,
    receipt: r?.receipt,
    run: r?.run,
    dispatch: r?.dispatch,
  };
  return { ...result, interpretation: describeMutationRequestState(result) };
}
function mailbox(
  run: Run,
  actor: string,
  input: Extract<Command, { action: "check" | "inbox" | "send" | "ask" | "reply" }>,
) {
  const now = Date.now();
  if (input.action === "check" || input.action === "inbox") {
    // Orca db/messages/role-mailbox-delivery.ts and mailbox-routing-page.ts.
    // Taking a batch and recording its replayable receipt share one document swap.
    const check = input.action === "check";
    const own = run.messages.filter((note) => note.to === actor);
    const ack = check ? input.ack : undefined;
    if (check && [input.unread, input.peek, input.all].filter(Boolean).length > 1)
      throw deny("Choose one of unread, peek or all.");
    if (ack && !own.some((note) => note.deliveryId === ack))
      throw deny("This delivery does not belong to your inbox.");
    const before = !check && input.before ? own.indexOf(find(own, input.before)) : own.length;
    const unread = check ? !input.all && (input.peek || input.unread !== false) : input.unread;
    const matches = own
      .slice(0, before)
      .filter(
        (note) =>
          (!unread || !note.read) && (!input.types || input.types.includes(note.type ?? "status")),
      );
    const limit = input.limit ?? 50;
    const messages = check && unread ? matches.slice(0, limit) : matches.slice(-limit);
    const deliveryId = check && unread && !input.peek && messages.length ? key("delivery") : null;
    if (deliveryId)
      for (const note of messages) {
        note.read = true;
        note.deliveryId = deliveryId;
      }
    return {
      runId: run.id,
      deliveryId,
      acknowledged: ack ?? null,
      deliveryAcknowledged: !!deliveryId,
      count: messages.length,
      hasMore: messages.length < matches.length,
      before: !check && messages.length < matches.length ? messages[0]?.id : undefined,
      messages: messages.map((note) => ({
        ...note,
        expired: !!note.expires && note.expires <= now && !note.answeredBy,
      })),
      contentTrust: "untrusted-subagent-output",
    };
  }
  const reply = input.action === "reply" ? find(run.messages, input.message) : undefined;
  if (reply && (reply.to !== actor || reply.answeredBy || (reply.expires && reply.expires <= now)))
    throw deny("This message cannot be answered.");
  const to = input.action === "reply" ? reply!.from : input.to;
  if (to === actor || (to !== "coordinator" && actor !== "coordinator"))
    throw deny("Address the coordinator or one of its workers.");
  if (to !== "coordinator" && !active(find(run.dispatches, to)))
    throw deny("This dispatch no longer accepts messages.");
  const note: Note = {
    id: key("message"),
    type:
      input.action === "ask"
        ? "question"
        : input.action === "send"
          ? (input.type ?? "status")
          : "status",
    from: actor,
    to,
    body: input.body,
    priority: input.action === "send" ? (input.priority ?? "normal") : "normal",
    createdAt: new Date(now).toISOString(),
    expires: input.action === "ask" ? now + 1000 * (input.timeoutSeconds ?? 300) : undefined,
    replyTo: reply?.id,
  };
  if (reply) {
    reply.read = true;
    if (reply.expires) reply.answeredBy = note.id;
  }
  run.messages.push(note);
  return { message: note.id, to, expires: note.expires, delivery: "inbox" };
}

export interface Caller {
  parentId: string;
  actor: string;
  workerId?: string;
}
export function workerForRead(state: Ledger, caller: Caller, input: Command) {
  if (input.action === "worker-read" && !caller.workerId) {
    const run = find(state.runs, input.run ?? state.current);
    return find(run.dispatches, input.dispatch);
  }
  throw deny("Only a coordinator can read worker output.");
}

export function applyCommand(
  state: Ledger,
  caller: Caller,
  input: Exclude<Command, { action: "worker-read" }>,
  receipt?: Receipt,
): Record<string, unknown> {
  const { parentId, actor } = caller;
  if (input.action === "send" && input.followUp && caller.workerId)
    throw deny("Only a coordinator may start a follow-up.");
  const workerRun = caller.workerId
    ? state.runs.find((run) =>
        run.dispatches.some(
          (d) =>
            d.id === actor &&
            active(d) &&
            d.parentId === parentId &&
            d.workerId === caller.workerId,
        ),
      )
    : undefined;
  if (caller.workerId && !workerRun) throw deny("No active assignment for this worker.");
  if (input.action === "request-show") return lookup(state, actor, input.requestId);
  if (input.action === "run-list") {
    const start = input.before ? state.runs.indexOf(find(state.runs, input.before)) + 1 : 0;
    const runs = state.runs.slice(start, start + (input.limit ?? 10)).map(summary);
    return { runs, current: state.current, hasMore: start + runs.length < state.runs.length };
  }
  if (input.action === "run-current")
    return { run: state.current ? summary(find(state.runs, state.current)) : null };
  if (input.action === "run-create") {
    const run = addRun(state, input.objective);
    if (receipt) receipt.run = run.id;
    return { run: summary(run) };
  }
  if (workerRun && input.run && input.run !== workerRun.id) throw deny("Use your assigned run.");
  const id = workerRun?.id ?? input.run ?? state.current;
  const run =
    !id && input.action === "worker-start" ? addRun(state, input.spec) : find(state.runs, id);
  if (receipt) receipt.run = run.id;
  let follow: { prior: Dispatch; latest: Dispatch } | undefined;
  if (input.action === "send" && !caller.workerId && input.to !== "coordinator") {
    const to = input.to.replace(/^dispatch:/, "");
    const plan = followUpPlan(run, { ...input, to });
    if (plan?.prior) {
      if (plan.prior.worktree)
        throw deny(
          "This worker has a detached checkout. Start another explicit worktree assignment to keep its changes separate.",
        );
      follow = { prior: plan.prior, latest: plan.latest };
      input = {
        action: "worker-start",
        spec: input.body,
        engine: plan.prior.engine,
        model: plan.prior.model,
        effort: plan.prior.effort,
        keepOpen: plan.prior.keepOpen,
      };
    } else input = { ...input, to: plan?.to ?? to };
  }
  switch (input.action) {
    case "run-use":
      state.current = run.id;
      return { run: summary(run) };
    case "run-show":
      return {
        run: summary(run),
        tasks: abbreviateOrchestrationTasks(run.tasks),
        gates: run.gates,
        workers: run.dispatches.map(workerInfo),
      };
    case "task-create":
      return { task: createTask(run, input) };
    case "task-list": {
      const tasks = run.tasks.filter(
        (t) =>
          (!input.status || t.status === input.status) && (!input.ready || t.status === "ready"),
      );
      return {
        tasks: input.brief ? abbreviateOrchestrationTasks(tasks) : tasks,
        count: tasks.length,
      };
    }
    case "task-update": {
      const task = find(run.tasks, input.task);
      if (input.status === "dispatched") {
        if (task.status !== "dispatched" || input.result)
          throw deny("Use dispatch to assign a worker.");
        return { task };
      }
      idle(run, task.id);
      if (held(run, task.id) && input.status !== "blocked")
        throw deny("Resolve pending gates first.");
      if (input.status === "ready" && !available(run, task))
        throw deny("Complete the dependencies first.");
      task.status = input.status;
      if (input.result) task.result = input.result;
      else if (input.status !== "completed" && input.status !== "failed") delete task.result;
      for (const other of run.tasks)
        if (other.deps.includes(task.id) && ["pending", "ready"].includes(other.status))
          other.status = available(run, other) ? "ready" : "pending";
      return { task };
    }
    case "gate-create": {
      const task = find(run.tasks, input.task);
      idle(run, task.id);
      const gate: Gate = {
        id: key("gate"),
        task: task.id,
        question: input.question,
        options: input.options ?? [],
        status: "pending",
      };
      run.gates.push(gate);
      task.status = "blocked";
      return { gate };
    }
    case "gate-resolve":
      return { gate: resolveGate(run, input.gate, input.resolution) };
    case "gate-list":
      return {
        gates: run.gates.filter(
          (g) =>
            (!input.task || g.task === input.task) && (!input.status || g.status === input.status),
        ),
      };
    case "dispatch":
    case "worker-start": {
      const task =
        input.action === "dispatch" ? find(run.tasks, input.task) : createTask(run, input);
      idle(run, task.id);
      if (task.status !== "ready" || !available(run, task) || held(run, task.id))
        throw deny("Only ready tasks can start.");
      if (follow) task.parent = follow.latest.task;
      const dispatch = key("dispatch");
      const brief = [
        "Misty coordinator run " + run.id,
        "Task " + task.id,
        "Dispatch " + dispatch,
        "Finish with your result.",
        ...(follow ? quotedPreviousAnswer(follow.prior) : []),
        ...run.gates
          .filter((g) => g.task === task.id && g.resolution)
          .map((g) => g.question + " — " + g.resolution),
      ].join("\n");
      if (brief.length > 8000) throw deny("Shorten the decision context before dispatch.");
      const row: Dispatch = {
        id: dispatch,
        task: task.id,
        followUpOf: follow?.latest.id,
        parentId,
        brief,
        engine: input.engine,
        model: input.model,
        effort: input.effort,
        browser: input.browser ?? false,
        worktree: input.worktree,
        ...workerSelection(input),
        keepOpen: input.keepOpen,
        status: "pending",
        createdAt: new Date().toISOString(),
      };
      if (follow) {
        const latest = find(run.dispatches, follow.latest.id);
        if (latest.nextDispatch || unsettled(latest))
          throw deny("This worker already has a follow-up.");
        latest.nextDispatch = dispatch;
      }
      run.dispatches.push(row);
      task.status = "dispatched";
      task.dispatch = dispatch;
      delete task.result;
      if (receipt) receipt.dispatch = dispatch;
      return { dispatch: workerInfo(row) };
    }
    // Orca worker-terminal-handlers.ts. Abandoning fences further delivery but
    // never implies a process exit. The user keeps control of the local CLI.
    case "worker-abandon": {
      const row = find(run.dispatches, input.dispatch);
      if (!active(row) || row.parentId !== parentId)
        throw deny("Only an active assignment owned by this parent can be abandoned.");
      if (
        state.requests.some(
          (r) => r.dispatch === row.id && r.state === "pending" && r.method === "worker-stop",
        )
      )
        throw deny("The stop request is still pending.");
      const task = find(run.tasks, row.task);
      row.abandoned = true;
      row.keepOpen = true;
      row.status = "failed";
      task.status = "blocked";
      for (const record of state.requests)
        if (record.dispatch === row.id && record.state === "pending") {
          record.receipt = { abandoned: true, dispatch: row.id };
          record.state = "completed";
          record.updatedAt = new Date().toISOString();
        }
      return {
        dispatch: workerInfo(row),
        warning: "The worker may still be running. Check Tasks before reassigning.",
      };
    }
    case "worker-keep-open":
    case "worker-retain":
    case "worker-release": {
      const row = find(run.dispatches, input.dispatch);
      if (input.action === "worker-release") {
        if (unsettled(row)) throw deny("Wait for confirmed exit before releasing a worker.");
        if (row.released) return { dispatch: row.id, state: "already_released" };
        row.released = true;
        row.keepOpen = false;
        return { dispatch: row.id, state: "released" };
      }
      row.keepOpen = true;
      row.released = false;
      return { dispatch: row.id, state: "retained" };
    }
    case "approve":
    case "deny": {
      const row = find(run.dispatches, input.dispatch);
      if (row.parentId !== parentId || !active(row) || !row.prompts?.includes(input.prompt))
        throw deny("This approval is no longer waiting for a person.");
      row.advice = { prompt: input.prompt, choice: input.action, reason: input.reason };
      return { dispatch: row.id, prompt: input.prompt, state: "awaiting_person" };
    }
    case "worker-list":
      return { workers: run.dispatches.map(workerInfo) };
    case "worker-stop":
    case "brief":
    case "worker-show":
    case "dispatch-show": {
      const d = find(run.dispatches, input.dispatch);
      if (caller.workerId && d.id !== actor) throw deny("Only your own brief is available.");
      const task = find(run.tasks, d.task);
      if (input.action === "worker-stop") {
        if (!active(d) || d.parentId !== parentId || d.workerId !== input.workerId)
          throw deny("This worker does not belong to this active parent.");
        if (receipt) receipt.dispatch = d.id;
      }
      if (input.action === "brief")
        return { dispatch: d.id, task: d.task, brief: d.brief, spec: task.spec };
      return { dispatch: workerInfo(d), task };
    }
    case "inbox":
    case "check":
    case "send":
    case "ask":
    case "reply":
      return mailbox(run, actor, input);
    case "reset": {
      if (run.dispatches.some(unsettled))
        throw deny("Settle all workers before resetting this run.");
      const clearTasks = input.scope !== "messages",
        clearMail = input.scope !== "tasks";
      const removed = {
        tasks: clearTasks ? run.tasks.length : 0,
        messages: clearMail ? run.messages.length : 0,
      };
      if (clearTasks) {
        run.tasks = [];
        run.gates = [];
        run.dispatches = [];
      }
      if (clearMail) run.messages = [];
      // Keep request IDs fenced even after clearing their data.
      for (const r of state.requests)
        if (
          r.run === run.id &&
          r !== receipt &&
          r.state === "completed" &&
          (!r.dispatch && ["send", "ask", "reply", "check"].includes(r.method)
            ? clearMail
            : clearTasks)
        )
          r.receipt = { cleared: true };
      return { reset: input.scope, removed };
    }
  }
}
