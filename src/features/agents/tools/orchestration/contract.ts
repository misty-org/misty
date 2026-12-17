// Adapted from Orca src/cli/orchestration and src/main/runtime/orchestration/db/orchestration-records.ts
// (MIT, Lovecast Inc.). Both MCP help and the desktop parser use this contract.
import { z } from "zod";
import {
  branchPattern,
  repoPattern,
  validWorkerSelection,
  workerBaseBranch,
  workerRepo,
} from "./worker_selection";

const id = z
  .string()
  .trim()
  .min(1)
  .max(200)
  .regex(/^[a-zA-Z0-9][a-zA-Z0-9_.:-]*$/);
const text = z.string().trim().min(1).max(4000);
const target = z.string().regex(/^[a-z0-9][a-z0-9._:/@+[\]~-]{0,199}$/i);
const brief = z.boolean().optional();
const status = z.enum(["pending", "ready", "dispatched", "completed", "failed", "blocked"]);
const requestId = id
  .optional()
  .describe("Use a unique request ID for recovery. Reuse only with identical arguments.");
const run = id.optional().describe("Defaults to the current run in this thread.");
const create = {
  spec: text,
  taskTitle: text.optional(),
  displayName: text.optional(),
  deps: z.array(id).max(100).optional(),
  parent: id.optional(),
};
// Orca worker-worktree-creation.ts distinguishes child and top-level placements.
export const workerPlacements = ["new-child", "new-top-level"] as const;
export type WorkerPlacement = (typeof workerPlacements)[number];

const worker = {
  engine: target.optional(),
  model: target.optional(),
  effort: target.optional().describe("Reasoning effort listed for this model on the selected CLI."),
  worktree: z
    .enum(workerPlacements)
    .optional()
    .describe(
      "Start a supervised worker in a detached worktree with approval. Choose new-child under this run or new-top-level for an independent worktree. Omit for the current folder. Uncommitted changes stay in the parent.",
    ),
  repo: z
    .string()
    .max(255)
    .regex(repoPattern)
    .refine(workerRepo)
    .optional()
    .describe(
      "Exact lowercase github.com/owner/name or gitlab.com/group/name of a local clone. Private non-channel runs only. Requires new-top-level, baseBranch and no browser. Never include a URL, path or .git suffix.",
    ),
  baseBranch: z
    .string()
    .max(255)
    .regex(branchPattern)
    .refine(workerBaseBranch)
    .optional()
    .describe(
      "Exact short name of an existing local branch. Requires an explicit worktree and no browser. Omit to use the current repository’s original base commit.",
    ),
  browser: z.boolean().optional(),
  keepOpen: z.boolean().optional(),
};
const message = { to: id.describe("Dispatch ID or coordinator"), body: text };
// Orca db/orchestration-records.ts. Lifecycle messages never settle a Misty
// process. Only an authenticated invocation result can do that.
const messageType = z.enum([
  "status",
  "dispatch",
  "worker_done",
  "merge_ready",
  "escalation",
  "handoff",
  "decision_gate",
  "question",
  "heartbeat",
]);
export type MessageType = z.infer<typeof messageType>;
const types = z.array(messageType).min(1).max(messageType.options.length).optional();
const limit = z.number().int().min(1).max(50).optional();
const priority = z.enum(["normal", "high", "urgent"]).optional();
const dispatch = id.describe("Dispatch ID returned at launch.");
export const commands = z.discriminatedUnion("action", [
  z
    .strictObject({ action: z.literal("run-create"), objective: text, requestId })
    .describe("Create and bind a local coordinator run to this thread."),
  z
    .strictObject({ action: z.literal("run-use"), run: id, requestId })
    .describe("Switch the active run in this thread."),
  z.strictObject({ action: z.literal("run-current") }).describe("Read the active run."),
  z
    .strictObject({
      action: z.literal("run-list"),
      limit: z.number().int().min(1).max(100).optional(),
      before: id.optional(),
    })
    .describe("List runs newest first, continuing before the last ID."),
  z
    .strictObject({ action: z.literal("run-show"), run: id })
    .describe("Inspect a run and its work."),
  z
    .strictObject({ action: z.literal("task-create"), ...create, run, requestId })
    .describe("Queue a task, optionally dependent on earlier tasks in the run."),
  z
    .strictObject({
      action: z.literal("task-list"),
      run,
      status: status.optional(),
      ready: z.boolean().optional(),
      brief,
    })
    .describe("List tasks and their dependency status."),
  z
    .strictObject({
      action: z.literal("task-update"),
      run,
      task: id,
      status,
      result: text.optional(),
      requestId,
    })
    .describe("Update an idle task. Active workers must settle first."),
  z
    .strictObject({
      action: z.literal("gate-create"),
      run,
      task: id,
      question: text,
      options: z.array(text.max(200)).max(16).optional(),
      requestId,
    })
    .describe("Block an idle task pending a decision."),
  z
    .strictObject({ action: z.literal("gate-resolve"), run, gate: id, resolution: text, requestId })
    .describe("Resolve a pending decision once. This does not grant tool permissions."),
  z
    .strictObject({
      action: z.literal("gate-list"),
      run,
      task: id.optional(),
      status: z.enum(["pending", "resolved"]).optional(),
    })
    .describe("List decisions for this run or task."),
  z
    .strictObject({ action: z.literal("dispatch"), run, task: id, ...worker, requestId })
    .refine(validWorkerSelection)
    .describe(
      "Start one ready task in a local child on an installed CLI. Returns immediately. Poll worker-show.",
    ),
  z
    .strictObject({
      action: z.literal("worker-start"),
      run,
      spec: text,
      taskTitle: text.optional(),
      displayName: text.optional(),
      ...worker,
      requestId,
    })
    .refine(validWorkerSelection)
    .describe("Create and launch a local task. Without an active run, creates a run."),
  z
    .strictObject({ action: z.literal("dispatch-show"), run, dispatch })
    .describe("Inspect a dispatch receipt and latest outcome."),
  z
    .strictObject({ action: z.literal("brief"), run, dispatch })
    .describe("Retrieve the assignment sent to this worker."),
  z
    .strictObject({ action: z.literal("worker-show"), run, dispatch })
    .describe("Inspect one local worker and its task."),
  z
    .strictObject({
      action: z.literal("worker-read"),
      run,
      dispatch,
      source: z.enum(["auto", "transcript", "terminal"]).optional(),
      cursor: z.union([z.string().max(2048), z.number().int().min(0)]).optional(),
      limit,
    })
    .describe(
      "Read local assistant output. Pass the returned cursor to continue when hasMore is true. Limit controls messages per page. Terminal reads are unavailable for structured workers.",
    ),
  z
    .strictObject({ action: z.literal("worker-list"), run })
    .describe("List the run's local workers."),
  z
    .strictObject({ action: z.literal("worker-stop"), run, dispatch, workerId: id, requestId })
    .describe(
      "Request confirmation to stop this parent's live worker. Supply both IDs from worker-show.",
    ),
  z
    .strictObject({ action: z.literal("worker-keep-open"), run, dispatch, requestId })
    .describe("Keep the worker's local result open in Tasks. Does not extend its permissions."),
  z
    .strictObject({ action: z.literal("worker-retain"), run, dispatch, requestId })
    .describe("Alias for worker-keep-open."),
  z
    .strictObject({ action: z.literal("worker-release"), run, dispatch, requestId })
    .describe(
      "Release a settled worker display while preserving history. Does not stop a process.",
    ),
  z
    .strictObject({ action: z.literal("worker-abandon"), run, dispatch, requestId })
    .describe(
      "Request confirmation to fence the assignment and block the task. Does not stop a process.",
    ),
  z
    .strictObject({
      action: z.literal("approve"),
      run,
      dispatch,
      prompt: text,
      reason: text,
      requestId,
    })
    .describe(
      "Recommend allowing this specific pending prompt in Tasks. Only a person can grant permissions.",
    ),
  z
    .strictObject({
      action: z.literal("deny"),
      run,
      dispatch,
      prompt: text,
      reason: text,
      requestId,
    })
    .describe(
      "Recommend denying this specific pending prompt in Tasks. The person makes the decision.",
    ),
  z
    .strictObject({ action: z.literal("request-show"), requestId: id })
    .describe("Look up a mutation receipt, including outcomes lost on disconnect."),
  z
    .strictObject({
      action: z.literal("send"),
      run,
      ...message,
      followUp: z
        .boolean()
        .optional()
        .describe(
          "Ask the user before starting a new local task for a finished dispatch. Reuses its CLI and a bounded answer excerpt in a fresh session.",
        ),
      type: messageType.optional(),
      priority,
      requestId,
    })
    .describe(
      "Leave a private note for a worker or coordinator. The recipient reads it with check.",
    ),
  z
    .strictObject({
      action: z.literal("ask"),
      run,
      ...message,
      timeoutSeconds: z.number().int().min(1).max(86400).optional(),
      requestId,
    })
    .describe("Post a timed question. Check for a reply using inbox."),
  z
    .strictObject({ action: z.literal("reply"), run, message: id, body: text, requestId })
    .describe("Reply to an addressed message or open question."),
  z
    .strictObject({
      action: z.literal("inbox"),
      run,
      unread: z.boolean().optional(),
      types,
      before: id.optional(),
      limit,
    })
    .describe("Read a page of private messages without marking them read. Continue with before."),
  z
    .strictObject({
      action: z.literal("check"),
      run,
      requestId,
      types,
      limit,
      unread: z.boolean().optional(),
      peek: z.boolean().optional(),
      all: z.boolean().optional(),
      ack: id.optional(),
      wait: z.boolean().optional(),
      timeoutMs: z.number().int().min(1).max(60000).optional(),
    })
    .describe(
      "Take one unread batch, or use peek or all without consuming. Set wait for up to 60s. Use ack with a previous deliveryId to confirm receipt.",
    ),
  z
    .strictObject({
      action: z.literal("reset"),
      run: id,
      scope: z.enum(["tasks", "messages", "all"]),
      requestId,
    })
    .describe("Request confirmation to clear scoped coordinator data for a named idle run."),
]);
export type Command = z.infer<typeof commands>;
export type TaskStatus = z.infer<typeof status>;
export const reads = new Set<Command["action"]>([
  "run-current",
  "run-list",
  "run-show",
  "task-list",
  "gate-list",
  "dispatch-show",
  "brief",
  "worker-show",
  "worker-read",
  "worker-list",
  "request-show",
  "inbox",
]);
export const workerActions = new Set<Command["action"]>([
  "brief",
  "inbox",
  "send",
  "reply",
  "ask",
  "check",
  "request-show",
]);
export function nativeCatalog() {
  return commands.options.map((option) => {
    const action = option.shape.action.value;
    return {
      action,
      read: reads.has(action),
      worker: workerActions.has(action),
      description: option.description,
      inputSchema: {
        ...z.toJSONSchema(option, { target: "draft-7" }),
        ...(action === "dispatch" || action === "worker-start"
          ? {
              dependencies: {
                repo: {
                  required: ["worktree", "baseBranch"],
                  properties: { worktree: { const: "new-top-level" } },
                },
                baseBranch: { required: ["worktree"], properties: { browser: { const: false } } },
              },
            }
          : {}),
      },
    };
  });
}
