// T3 Code workflowAgent.ts (3230a8a3, MIT © 2026 T3 Tools Inc., see NOTICE).
// Plain-string results are the final assistant reply. Never collect tool
// payloads, history, reasoning, or the latest unrelated reply in the thread.
import { formatResult, validResultFields } from "./workflow_result";
import type { WorkflowInboxRun } from "@misty/ui";
import { apiSessionInvalidEvent } from "@/api/client/session";
import { onSpaceWindowSwitch } from "@/features/app-windows";
import { threadAPI, visibleConversationContent } from "@/features/agents";
import type { SpaceConversation } from "@/features/spaces/api/dto/entities";
import { ownedBy, reviewSteps, workflowThreads, type WorkflowRun } from "./hub_automation";
import { currentLinkedOwner, linkedOwner } from "./linked_thread";

type Message = Awaited<ReturnType<typeof threadAPI.messages>>["messages"][number];
type Channel = Pick<
  SpaceConversation,
  | "id"
  | "space_id"
  | "kind"
  | "audience"
  | "readable"
  | "project_member"
  | "archived_at"
  | "created_by_user_id"
>;
function check(value: unknown): asserts value {
  if (!value) throw Error("Workflow results unavailable");
}
function record(value: unknown) {
  return value && typeof value === "object" && !Array.isArray(value)
    ? (value as Record<string, unknown>)
    : undefined;
}

const pageSize = 50;
const maxBranchMessages = 200;
type Thread = Awaited<ReturnType<typeof threadAPI.list>>["threads"][number];

function branchHead(available: Thread[], run: WorkflowRun, id: string) {
  const matching = available.filter((row) => row.id === id);
  const thread = matching[0];
  check(
    matching.length === 1 &&
      thread &&
      thread.space_id === run.space_id &&
      thread.conversation_id === run.channel_id &&
      thread.main === false &&
      thread.maker_user_id === run.created_by &&
      (thread.members === undefined ||
        (Array.isArray(thread.members) &&
          thread.members.every((member) => member === run.created_by))) &&
      !thread.importing &&
      !thread.imported &&
      Number.isSafeInteger(thread.last_seq) &&
      thread.last_seq > 0,
  );
  return thread.last_seq;
}

// Keep only the two kinds of messages needed to match a turn. Never hold on
// to whole pages of tool results or model reasoning between requests.
function collectTurn(rows: Message[], row: Message) {
  if (row.kind === "person") rows.push(row);
  if (row.kind !== "agent") return;
  const body = record(row.body);
  const message = record(body?.message);
  rows.push({
    ...row,
    body: {
      v: body?.v,
      done: body?.done,
      message: {
        role: message?.role,
        state: message?.state,
        content: message?.content,
        createdAt: message?.createdAt,
        durationMs: message?.durationMs,
      },
    },
  });
}

async function branchHistory(
  run: WorkflowRun,
  thread: string,
  head: number,
  signal: AbortSignal,
  verify: () => void,
) {
  const ids = new Set<string>(),
    positions = new Set<number>();
  const rows: Message[] = [];
  let before: number | undefined;
  for (;;) {
    // Sequence numbers are global. A full final page can end above 1,
    // so probe one more row at the limit rather than assuming completion.
    const limit = ids.size === maxBranchMessages ? 1 : pageSize;
    const { messages } = await threadAPI.messages(
      run.space_id,
      run.channel_id,
      thread,
      before,
      limit,
      undefined,
      signal,
    );
    verify();
    check(
      Array.isArray(messages) &&
        messages.length <= limit &&
        ids.size + messages.length <= maxBranchMessages,
    );
    for (const row of messages) {
      check(
        typeof row.id === "string" &&
          row.id &&
          !ids.has(row.id) &&
          row.kind !== "move" &&
          row.thread_id === thread &&
          Number.isSafeInteger(row.seq) &&
          row.seq > 0 &&
          !positions.has(row.seq) &&
          (before === undefined || row.seq < before),
      );
      ids.add(row.id);
      positions.add(row.seq);
      collectTurn(rows, row);
    }
    if (before === undefined) check(head === Math.max(...positions));
    // Read to the beginning even when all pairs were on the first page.
    // Any older move invalidates this branch.
    const oldest = Math.min(...positions);
    if (messages.length < limit || oldest === 1) return { rows, paged: before !== undefined };
    before = oldest;
  }
}

type Timing = { name: string; branch: number; startMs: number; durationMs: number };

function branchValue(
  account: string,
  steps: WorkflowRun["steps"],
  branch: number,
  rows: Message[],
  timings: Timing[],
) {
  let previous = 0,
    output = "";
  for (const step of steps.filter((step) => (step.branch ?? 1) === branch)) {
    const prompts = rows.filter(
      (row) => row.kind === "person" && row.client_nonce === step.queue_nonce,
    );
    const prompt = prompts[0];
    check(
      prompts.length === 1 &&
        prompt &&
        prompt.seq > previous &&
        !prompt.edited_at &&
        !prompt.stopped_by &&
        prompt.sender_user_id === account,
    );
    const sent = record(prompt.body);
    check(sent?.v === 1 && sent.text === step.message);
    const replies = rows.filter((row) => row.kind === "agent" && row.reply_to === prompt.id);
    const reply = replies[0];
    check(
      replies.length === 1 &&
        reply &&
        reply.seq > prompt.seq &&
        !reply.stopped_by &&
        !reply.edited_at &&
        reply.runner_user_id === account &&
        reply.sender_user_id === account,
    );
    const body = record(reply.body),
      message = record(body?.message);
    check(
      (body?.v === 1 || body?.v === 2) &&
        body.done === true &&
        message?.role === "assistant" &&
        message.state === "completed" &&
        typeof message.content === "string",
    );
    const startMs = typeof message.createdAt === "string" ? Date.parse(message.createdAt) : NaN;
    const durationMs = message.durationMs;
    if (
      Number.isSafeInteger(startMs) &&
      startMs > 0 &&
      typeof durationMs === "number" &&
      Number.isSafeInteger(durationMs) &&
      durationMs > 0 &&
      Number.isSafeInteger(startMs + durationMs)
    ) {
      timings.push({ name: step.name, branch, startMs, durationMs });
    }
    previous = reply.seq;
    output = visibleConversationContent(message.content, "assistant");
    check(output.trim());
  }
  return output;
}

// T3 WorkflowRunFeed shows the most recent result before an approval.
// A Misty gate is tied to a single branch. Never fall back to the newest
// reply in another branch when this one has no completed predecessor.
function resultPlan(run: WorkflowRun) {
  const threads = workflowThreads(run);
  if (!threads || !run.steps.length || run.steps.length > 12) return;
  if (!threads.size) {
    if (
      !run.thread_id ||
      !/^[a-zA-Z0-9_-]{1,128}$/.test(run.thread_id) ||
      run.steps.some(
        (step) => !step.id || step.output_fields !== undefined || step.output_join !== undefined,
      ) ||
      new Set(run.steps.map((step) => step.id)).size !== run.steps.length
    )
      return;
    threads.set(1, run.thread_id);
  }
  const receipts = run.steps.flatMap((s) => (s.queue_nonce ? [s.queue_nonce] : []));
  if (new Set(receipts).size !== receipts.length) return;
  const pending = run.pending_approval;
  let steps = run.steps;
  let prior: { name: string; branch?: number; approval: string } | undefined;
  if (pending) {
    const gate = reviewSteps(run)[0];
    if (
      !gate?.needs_review ||
      gate.queue_nonce ||
      gate.error ||
      gate.name !== pending.title ||
      gate.status !== "waiting_approval"
    )
      return;
    steps = run.steps
      .slice(0, run.steps.indexOf(gate))
      .filter((step) => step.branch === gate.branch);
    const last = steps.at(-1);
    if (!last) return;
    const branch = gate.branch ?? 1;
    const id = threads.get(branch);
    if (!id) return;
    prior = { name: last.name, branch: gate.branch, approval: gate.id };
    threads.clear();
    threads.set(branch, id);
  } else if (run.status !== "queued") return;
  if (
    steps.some(
      (step) =>
        step.status !== "queued" ||
        step.error ||
        !step.queue_nonce ||
        !/^auto_[0-9a-f-]{36}$/.test(step.queue_nonce),
    )
  )
    return;
  return { threads, steps, prior };
}

export function workflowOutput(
  run: WorkflowRun,
  space: string,
  account: string,
  channel: Channel | undefined,
): WorkflowInboxRun["readOutput"] {
  if (
    !ownedBy(run, space, account) ||
    !account ||
    !space ||
    !channel ||
    channel.kind !== "agent" ||
    channel.audience !== "single" ||
    channel.id !== run.channel_id ||
    channel.space_id !== space ||
    channel.created_by_user_id !== account ||
    channel.readable === false ||
    channel.project_member === false ||
    channel.archived_at ||
    ![space, run.channel_id].every((id) => /^[a-zA-Z0-9_-]+$/.test(id)) ||
    run.steps.some(
      (step, i) =>
        (step.output_join !== undefined || step.output_fields !== undefined) &&
        i !== run.steps.length - 1,
    )
  )
    return;
  const plan = resultPlan(run);
  if (!plan) return;
  const { threads, steps, prior } = plan;
  // A pending decision shows one plain reply, never the final join.
  const join = prior ? undefined : run.steps.at(-1)?.output_join;
  const fields = prior ? undefined : run.steps.at(-1)?.output_fields;
  if (fields !== undefined && (join !== undefined || !validResultFields(fields, threads.size)))
    return;
  if (
    join !== undefined &&
    (!Array.isArray(join) ||
      join.length !== threads.size + 1 ||
      join.some((s) => typeof s !== "string" || s.includes("\0")) ||
      new TextEncoder().encode(join.join("")).length > 4096)
  )
    return;
  const owner = linkedOwner(account, space);
  const current = () => currentLinkedOwner(owner);
  return {
    prior,
    key: JSON.stringify([
      owner,
      run.id,
      run.channel_id,
      run.thread_id,
      run.target_device_id,
      prior,
      steps.map((s) => [s.id, s.thread_id, s.queue_nonce]),
      join,
      fields,
    ]),
    current,
    onInvalidate(clear) {
      const off = onSpaceWindowSwitch(clear);
      window.addEventListener(apiSessionInvalidEvent, clear);
      return () => {
        off();
        window.removeEventListener(apiSessionInvalidEvent, clear);
      };
    },
    async read(signal, timing) {
      function verify() {
        signal.throwIfAborted();
        check(current());
      }
      verify();
      const { threads: available } = await threadAPI.list(space, run.channel_id, undefined, signal);
      verify();
      const values: string[] = [];
      const timings: Timing[] = [];
      let paged = false;
      for (const [branch, id] of threads) {
        const history = await branchHistory(
          run,
          id,
          branchHead(available, run, id),
          signal,
          verify,
        );
        verify();
        paged ||= history.paged;
        values.push(branchValue(account, steps, branch, history.rows, timings));
      }
      // A rewind on any branch while fetching older pages changes its head.
      // Check the same private thread identities again before exposing text.
      if (paged || prior) {
        const latest = await threadAPI.list(space, run.channel_id, undefined, signal);
        verify();
        for (const id of threads.values()) {
          check(branchHead(available, run, id) === branchHead(latest.threads, run, id));
        }
      }
      const text = fields
        ? formatResult(fields, values)
        : join
          ? values.reduce((result, value, i) => result + value + join[i + 1], join[0]!)
          : values.join("\n\n");
      check(new TextEncoder().encode(text).length <= 256 * 1024);
      // Only compare timestamps from one explicitly targeted computer. Old
      // turns with missing clocks still have their ordinary result text.
      if (!prior && !run.thread_id && run.target_device_id && timings.length === steps.length)
        timing?.(timings);
      return text;
    },
  };
}
