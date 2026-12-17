// Adapted from Orca's coordinator-run-store, mutation-receipts and worker dispatch
// (MIT, Lovecast Inc.). Misty binds to the local conversation instead of an Electron pane.
import { itemsOfEvents } from "@/features/agents/turns/turn_items_store";
import { turnView } from "@/features/agents/turns/turn_view";
import { localDocuments } from "@/features/agents/conversations/state/local_chats";
import { assertDelegationScope } from "@/features/agents/runs/local-run/delegation_target";
import { readRunFollow } from "@/features/agents/runs/invocations/invocation_subscription";
import { loadRunEntry, recordedRuns, type RunEntry } from "@/features/agents/tools/run_contexts";
import { LocalToolRejected, type LocalToolRequest } from "@/features/agents/tools/host";
import { childrenOf, clip, type Child } from "@/features/agents/tools/delegation_tools";
import { delegatedWorker, launchDelegation } from "@/features/agents/tools/delegation_runs";
import { archiveMessages, archiveBudget, pageMessages } from "./worker_output";
import { reviewWorkers, workerResults, type WorkerReview } from "./worker_dock";
import { assignment, callFor, matchesPlacement, recoverChild } from "./dispatch_recovery";
import { sameWorkerSelection, selectedWorkerRef } from "./worker_selection";
import { commands, reads, workerActions, type Command } from "./contract";
import {
  active,
  unsettled,
  applyCommand,
  deny,
  empty,
  requested,
  resolveGate,
  settle,
  workerInfo,
  workerForRead,
  type Caller,
  type Ledger,
  type Receipt,
  type Run,
  type Dispatch,
} from "./state";

async function digest(value: unknown) {
  const hash = await crypto.subtle.digest(
    "SHA-256",
    new TextEncoder().encode(JSON.stringify(value)),
  );
  return Array.from(new Uint8Array(hash), (v) => v.toString(16).padStart(2, "0")).join("");
}
interface Owner {
  account: string;
  agentId: string;
  spaceId: string;
  conversationId: string;
  runId: string;
}

async function repository(parent: Owner, signal: AbortSignal) {
  const { account, runId, spaceId, agentId, conversationId } = parent;
  const verify = () => {
    signal.throwIfAborted();
    assertDelegationScope({ owner: account, parentRunId: runId, spaceId });
  };
  verify();
  // Non-chat entry points have no stable conversation. Keep them invocation-private.
  const key =
    "orchestration:" +
    (await digest([
      account,
      spaceId,
      agentId,
      conversationId || null,
      conversationId ? null : runId,
    ]));
  async function access<T>(change: (state: Ledger) => T, write = true) {
    for (let tries = 0; tries < 16; tries++) {
      verify();
      const raw = await localDocuments.get(account, "run", key);
      verify();
      const state: Ledger = raw ? JSON.parse(raw) : empty();
      if (state.version !== 1) throw deny("Unsupported coordinator data version.");
      const value = change(state);
      if (!write) return value;
      const next = JSON.stringify({ ...state, conversationId: conversationId || undefined });
      if (next === raw) return value;
      if (new TextEncoder().encode(next).byteLength > 16 * 1024 * 1024)
        throw deny(
          "This local coordination history is full. Clear finished work before adding more.",
        );
      if (await localDocuments.swap(account, "run", key, raw, next)) {
        verify();
        return value;
      }
    }
    throw deny("The run changed in another window. Retry with the same request ID.");
  }
  return { verify, access };
}
type Store = Awaited<ReturnType<typeof repository>>;
function complete(record: Receipt, body: Record<string, unknown>) {
  record.receipt = structuredClone(body);
  record.state = "completed";
  record.updatedAt = new Date().toISOString();
  return { ...record.receipt, requestId: record.requestId };
}
function attach(run: Run, row: Dispatch, worker: Child, receipts: Receipt[]) {
  const workerId = worker.runId;
  if (row.workerId && row.workerId !== workerId) throw deny("Dispatch ownership changed.");
  if (row.status === "pending") {
    row.workerId = workerId;
    row.engine = worker.engine;
    row.model = worker.model;
    row.effort = worker.effort;
    row.status = "dispatched";
    row.state = "running";
  }
  for (const record of receipts) {
    if (record.state === "pending" && record.dispatch === row.id && record.method !== "worker-stop")
      complete(record, { run: run.id, dispatch: workerInfo(row) });
  }
}

async function refresh(store: Store, owner: Owner, requestingWorker?: string) {
  const pending = await store.access(
    (state) =>
      state.runs.flatMap((run) =>
        run.dispatches
          .filter(
            (d) =>
              unsettled(d) &&
              (!requestingWorker || (d.parentId === owner.runId && !d.workerId && !d.abandoned)),
          )
          .map((row) => ({
            row,
            spec: row.workerId ? undefined : run.tasks.find((t) => t.id === row.task)?.spec,
          })),
      ),
    false,
  );
  const entries = pending.map((item) => item.row);
  const waiting = new Set<string>();
  if (!entries.length) return waiting;
  // Only read previously authorized children, including the narrow window where
  // creation was recorded in the delegation ledger but its receipt was lost.
  const parents = [...new Set(entries.map((row) => row.parentId))];
  const rosters = new Map(
    await Promise.all(
      parents.map(async (id) => [id, await childrenOf(owner.account, id)] as const),
    ),
  );
  const records = await recordedRuns([
    ...parents,
    ...Array.from(rosters.values()).flatMap((children) =>
      children.filter((c) => c.coordinated).map((c) => c.runId),
    ),
  ]);
  const sameScope = (entry?: RunEntry) =>
    entry &&
    entry.spaceId === owner.spaceId &&
    entry.account === owner.account &&
    entry.agentId === owner.agentId;
  const updates = await Promise.all(
    pending.map(async ({ row, spec }) => {
      const parent = records.get(row.parentId);
      if (
        !parent ||
        !sameScope(parent) ||
        parent.parentRunId ||
        parent.conversationId !== owner.conversationId
      )
        return;
      let child = rosters
        .get(row.parentId)
        ?.find((c) => c.callId === callFor(row) && c.taskIndex === 0);
      let follow: Awaited<ReturnType<typeof readRunFollow>> | undefined;
      if (!child && spec) {
        const recovered = await recoverChild(parent, row, spec, store.verify, requestingWorker);
        if (!recovered) return;
        ({ child, follow } = recovered);
      } else {
        if (
          !child?.coordinated ||
          (row.workerId && row.workerId !== child.runId) ||
          (requestingWorker && child.runId !== requestingWorker)
        )
          return;
        const member = records.get(child.runId);
        if (
          !sameScope(member) ||
          member?.parentRunId !== row.parentId ||
          !matchesPlacement(row, member, parent)
        )
          return;
        store.verify();
        follow = await readRunFollow(child.runId).catch(() => undefined);
      }
      const state = follow?.state ?? child.state;
      if (state === "missing") return;
      const answers = follow?.events.flatMap((e) =>
        e.type === "assistant.message" ? [e.text] : [],
      );
      const failure = follow?.events.find((e) => e.type === "invocation.failed");
      return {
        id: row.id,
        placement: row,
        child,
        prompts: follow
          ? (turnView(itemsOfEvents(follow.events))?.approvals.map((item) => item.requestId) ?? [])
          : undefined,
        state,
        transcript: archiveMessages(answers ?? [], child.answer),
        answer: clip(answers?.at(-1) ?? child.answer, 6000),
        error: clip(failure?.type === "invocation.failed" ? failure.error : child.error, 2000),
      };
    }),
  );
  const byId = new Map(updates.flatMap((update) => (update ? [[update.id, update] as const] : [])));
  for (const result of byId.values()) if (result.prompts?.length) waiting.add(result.child.runId);
  if (!byId.size) return waiting;
  await store.access((state) => {
    const saveArchive = archiveBudget(state);
    for (const run of state.runs)
      for (const d of run.dispatches) {
        const update = byId.get(d.id);
        if (!update || !unsettled(d) || !sameWorkerSelection(update.placement, d)) continue;
        if (d.abandoned) {
          d.state = update.state;
          d.workerId = update.child.runId;
          continue;
        }
        d.prompts = update.prompts;
        if (d.advice && !d.prompts?.includes(d.advice.prompt)) delete d.advice;
        attach(run, d, update.child, state.requests);
        saveArchive(d, update.transcript);
        settle(run, d, update.state, update.answer, update.error);
        if (!active(d)) {
          for (const record of state.requests) {
            if (
              record.dispatch === d.id &&
              record.method === "worker-stop" &&
              record.state === "pending"
            )
              complete(record, {
                run: run.id,
                dispatch: workerInfo(d),
                outcome: update.state === "canceled" ? "stopped" : "settled",
              });
          }
        }
      }
  });
  return waiting;
}

async function callerFor(request: LocalToolRequest, command: Command) {
  const entry = await loadRunEntry(request.runId);
  if (!entry || entry.runId !== request.runId || !entry.account)
    throw deny("No local run context.");
  if (entry.collaborationMode === "plan" && !reads.has(command.action))
    throw deny("Plan mode is read-only.");
  if (entry.parentRunId && !workerActions.has(command.action))
    throw deny("Only a coordinator can perform that action.");
  const parent = entry.parentRunId ? await loadRunEntry(entry.parentRunId) : entry;
  if (
    !parent ||
    parent.parentRunId ||
    parent.runId !== (entry.parentRunId || entry.runId) ||
    parent.account !== entry.account ||
    parent.agentId !== entry.agentId ||
    parent.spaceId !== entry.spaceId
  )
    throw deny("This local assignment is unavailable.");
  const store = await repository(parent, request.signal);
  if (!entry.parentRunId) {
    await refresh(store, parent);
    return { store, parent, caller: { parentId: parent.runId, actor: "coordinator" } };
  }
  const current = async () => {
    const rows = await childrenOf(parent.account, parent.runId);
    const row = rows.find((c) => c.runId === entry.runId);
    if (!row?.coordinated || row.taskIndex !== 0) return;
    return store.access(
      (state) =>
        state.runs
          .flatMap((r) => r.dispatches)
          .find(
            (d) =>
              active(d) &&
              d.parentId === parent.runId &&
              d.workerId === entry.runId &&
              matchesPlacement(d, entry, parent) &&
              callFor(d) === row.callId,
          )?.id,
      false,
    );
  };
  let actor = await current();
  if (!actor) {
    // An eager worker can send its first note while start is still returning.
    await refresh(store, parent, entry.runId);
    actor = await current();
  }
  if (!actor) throw deny("No active assignment for this worker.");
  return { store, parent, caller: { parentId: parent.runId, workerId: entry.runId, actor } };
}

function reservation(state: Ledger, record: Receipt) {
  const run = state.runs.find((r) => r.id === record.run);
  const dispatch = run?.dispatches.find((d) => d.id === record.dispatch);
  const task = run?.tasks.find((t) => t.id === dispatch?.task);
  if (!run || !dispatch || !task) throw deny("This reservation is unavailable.");
  return { run, dispatch, task };
}

// Other windows share the encrypted ledger, so a renderer event alone cannot
// wake every reader. Release the document between attempts and recheck scope
// on every wake. Cancellation never consumes the next batch.
function waitForMail(ms: number, signal: AbortSignal) {
  signal.throwIfAborted();
  return new Promise<void>((resolve) => {
    function resume() {
      clearTimeout(timer);
      signal.removeEventListener("abort", resume);
      resolve();
    }
    const timer = setTimeout(resume, ms);
    signal.addEventListener("abort", resume, { once: true });
  });
}

async function execute(
  store: Store,
  caller: Caller,
  parent: RunEntry,
  request: LocalToolRequest,
  command: Exclude<Command, { action: "worker-read" }>,
  requestId: string,
  fingerprint: string,
) {
  const previous = (state: Ledger) => {
    const row = requested(state, caller.actor, requestId);
    if (row && row.fingerprint !== fingerprint)
      throw deny("This request ID was used with different arguments.");
    return row;
  };
  const deadline =
    command.action === "check" && command.wait
      ? performance.now() + (command.timeoutMs ?? 15000)
      : undefined;
  let target = command;
  const attempt = () =>
    store.access((state) => {
      const old = previous(state);
      if (old?.state === "completed") return { outcome: { ...old.receipt, requestId } };
      const now = new Date().toISOString();
      const record: Receipt = old ?? {
        requestId,
        actor: caller.actor,
        method: command.action,
        fingerprint,
        state: "pending",
        createdAt: now,
        updatedAt: now,
      };
      if (!old) {
        const result = applyCommand(state, caller, target, record);
        if (deadline !== undefined) {
          if (result.count === 0 && performance.now() < deadline && record.run)
            return { waitFor: record.run };
          result.timedOut = result.count === 0;
        }
        state.requests.push(record);
        if (!record.dispatch) return { outcome: complete(record, result) };
      }
      const { run, dispatch, task } = reservation(state, record);
      if (
        (command.action === "dispatch" || command.action === "worker-start") &&
        !sameWorkerSelection(command, dispatch)
      )
        throw deny("The reserved worker placement changed. Start a new assignment.");
      if (dispatch.parentId !== parent.runId)
        throw deny("This assignment is pending under a different invocation. Check request-show.");
      return { dispatch, runId: run.id, spec: task.spec };
    });
  let nextFollow = performance.now() + 1000;
  let reserve = await attempt();
  while (reserve.waitFor && command.action === "check" && deadline !== undefined) {
    target = { ...command, run: reserve.waitFor };
    await waitForMail(Math.min(400, deadline - performance.now()), request.signal);
    if (!caller.workerId && performance.now() >= nextFollow) {
      await refresh(store, parent);
      nextFollow = performance.now() + 1000;
    }
    reserve = await attempt();
  }
  if (reserve.outcome) return reserve.outcome;
  const d = reserve.dispatch;
  if (!d) throw deny("The worker launch has no reservation.");
  const finish = (change: (run: Run, row: Dispatch) => Record<string, unknown>) =>
    store.access((state) => {
      const record = previous(state);
      if (!record) throw deny("No receipt for this dispatch.");
      if (record.state === "completed") return { ...record.receipt, requestId };
      const { run, dispatch } = reservation(state, record);
      return complete(record, { run: run.id, ...change(run, dispatch) });
    });
  if (command.action === "worker-stop") {
    const outcome = await delegatedWorker(parent.runId, command.workerId, {
      stop: true,
      signal: request.signal,
    });
    return finish((run, row) => {
      // Without a saved transcript, worker-read already pages the bounded
      // final answer. Keep that fallback out of the archive byte budget.
      settle(run, row, outcome.state, clip(outcome.answer, 6000), clip(outcome.error, 2000));
      return {
        dispatch: workerInfo(row),
        outcome: outcome.outcome === "running" ? "unconfirmed" : outcome.outcome,
      };
    });
  }
  const callId = callFor(d);
  try {
    store.verify();
    if (!parent.engineId) throw deny("Choose an installed local CLI for the coordinator first.");
    await launchDelegation(
      {
        ...request,
        callId,
        input: {
          browser: d.browser,
          tasks: [assignment(d, reserve.spec, parent)],
        },
      },
      true,
    );
  } catch (error) {
    // Only a definitive rejection before creation can settle the reservation.
    // An ambiguous response must preserve the same native idempotency key.
    const rejection =
      d.worktree && error === "worker_checkout_rejected"
        ? deny(
            selectedWorkerRef(d)
              ? "Could not verify the approved repository or branch. Choose an existing local checkout and short branch name."
              : "Could not start the detached worker. Use a supervised local thread with a linked worktree at its original base commit.",
          )
        : error;
    if (!(rejection instanceof LocalToolRejected) || request.signal.aborted) throw error;
    if (
      !(await childrenOf(parent.account, parent.runId)).some((child) => child.callId === callId)
    ) {
      return finish((run, row) => {
        settle(run, row, "failed", undefined, rejection.message);
        return { dispatch: workerInfo(row), error: rejection.message };
      });
    }
  }
  const worker = (await childrenOf(parent.account, parent.runId)).find(
    (child) => child.callId === callId && child.taskIndex === 0,
  );
  if (!worker) throw deny("No launch receipt yet. Check request-show with the original ID.");
  return finish((run, row) => {
    if (row.abandoned) return { abandoned: true, dispatch: row.id };
    attach(run, row, worker, []);
    return { dispatch: workerInfo(row) };
  });
}

export async function coordinate(request: LocalToolRequest) {
  const parsed = commands.safeParse(request.input);
  if (!parsed.success)
    throw deny(
      "Invalid coordination arguments. Use help with the orchestration action for its schema.",
    );
  const command = parsed.data;
  const { store, parent, caller } = await callerFor(request, command);
  if (command.action === "worker-read") {
    const row = await store.access((state) => workerForRead(state, caller, command), false);
    const page = await pageMessages(row, command);
    store.verify();
    return {
      worker: workerInfo(row),
      answer: row.answer,
      error: row.error,
      contentTrust: "untrusted-subagent-output",
      ...page,
    };
  }
  if (reads.has(command.action))
    return store.access((state) => applyCommand(state, caller, command), false);
  const requestId =
    ("requestId" in command && command.requestId) ||
    "request_" + (await digest([request.runId, request.callId]));
  if (!request.callId.trim() || requestId.length > 200) throw deny("Supply a valid request ID.");
  const fingerprint = await digest({ ...command, requestId });
  return execute(store, caller, parent, request, command, requestId, fingerprint);
}

// The Tasks pane binds to the selected thread through a recorded invocation.
// The person may resolve a coordination decision, never a provider approval.
export async function threadRuns(
  parentId: string,
  conversationId: string,
  signal: AbortSignal,
  decision?: { run: string; gate: string; resolution: string } | WorkerReview,
  expected?: { account: string; spaceId: string; agentId?: string; channelId?: string },
) {
  const parent = (await recordedRuns([parentId])).get(parentId);
  // Invocation contexts expire after a day. Read the durable thread history
  // from its full owner key, without restoring access to any engine.
  const owner =
    parent ??
    (expected?.agentId && !decision
      ? { ...expected, agentId: expected.agentId, conversationId, runId: parentId }
      : undefined);
  if (
    !parentId ||
    !conversationId ||
    !owner ||
    (expected?.channelId &&
      parent?.coordinatorOrigin &&
      parent.coordinatorOrigin.channel !== expected.channelId) ||
    (expected &&
      (owner.account !== expected.account ||
        owner.spaceId !== expected.spaceId ||
        (expected.agentId && owner.agentId !== expected.agentId))) ||
    parent?.parentRunId ||
    owner.runId !== parentId ||
    owner.conversationId !== conversationId
  )
    throw deny("No local coordinator for this conversation.");
  const store = await repository(owner, signal);
  const waiting = parent ? await refresh(store, parent) : new Set<string>();
  return store.access((state) => {
    if (decision && "settlements" in decision) {
      reviewWorkers(state.runs, decision);
    } else if (decision) {
      const run = state.runs.find((r) => r.id === decision.run);
      const value = decision.resolution.trim();
      if (!run || !value || value.length > 4000) throw deny("Choose a decision for this task.");
      resolveGate(run, decision.gate, value);
    }
    return {
      current: state.current,
      runs: state.runs.map(({ id, objective, gates, tasks, dispatches }) => ({
        id,
        historical: !parent,
        objective,
        gates,
        tasks,
        results: workerResults(id, tasks, dispatches),
        retained: dispatches
          .filter((d) => d.keepOpen || (d.worktree && d.workerId && !d.released))
          .map((d) => ({
            id: d.id,
            title: tasks.find((t) => t.id === d.task)?.displayName ?? "Worker",
            worktree: d.worktree,
            worktreeId:
              d.worktree && /^invocation_[a-f0-9-]{36}$/.test(d.workerId ?? "")
                ? d.workerId?.replace(/^invocation_/, "worker_")
                : undefined,
            engine: d.engine,
            model: d.model,
            effort: d.effort,
            state: d.abandoned ? "Abandoned" : (d.state ?? d.status),
            result: d.transcript?.messages.at(-1) || d.answer || d.error,
            earlier: d.transcript?.messages.slice(0, -1),
            partial: d.transcript?.omitted ?? (!!d.answer && d.answer.endsWith("…")),
          })),
        waiting: dispatches.flatMap((d) =>
          d.workerId && waiting.has(d.workerId) && active(d) && d.prompts?.length
            ? [{ workerId: d.workerId, prompts: d.prompts, advice: d.advice }]
            : [],
        ),
      })),
    };
  }, !!decision);
}
