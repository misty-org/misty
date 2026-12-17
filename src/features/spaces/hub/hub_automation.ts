import { spaceRequest } from "@/features/spaces/api/api";
import type { WorkflowResultField } from "./workflow_result";

export type AutomationMode = "workflows" | "schedules" | "runs" | "events";

export type ScheduleDraft = {
  name: string;
  message: string;
  schedule: string;
  enabled: boolean;
  channel_id: string;
  target_device_id?: string;
};

type OwnedAutomation = {
  space_id: string;
  created_by: string;
  id: string;
  channel_id: string;
  target_device_id?: string;
};
export type AutomationSchedule = ScheduleDraft &
  OwnedAutomation & {
    config_version?: string;
    last_status?: string;
    next_run_at?: string;
    last_run_at?: string;
    last_error?: string;
  };

export const scheduleRunLabels = {
  failed: "Couldn’t queue",
  unavailable: "Thread unavailable",
  blocked: "Computer refused request",
  queued: "Queued",
  removed: "Removed from queue",
  stopped: "Stopped",
  canceled: "Tracking ended",
  running: "Running",
  replied: "Agent replied",
  sent: "Sent",
} as const;

export type ScheduleAttempt = {
  id: string;
  channel_id: string;
  automatic: boolean;
  attempted_at: string;
  status: keyof typeof scheduleRunLabels;
  thread_id?: string;
};

// Orca's use-automation-runs-dashboard fetches 100 runs per owner and
// follows its per-schedule cursor. The host verifies the reviewed revision
// on every read, including direct lookups of older saved output.
const runsPageSize = 100;
const validAttempt = (id: unknown): id is string =>
  typeof id === "string" && id.length > 0 && id.length <= 128 && !/[^a-zA-Z0-9_-]/.test(id);
function verifyAttempts(rows: ScheduleAttempt[], channel: string) {
  const seen = new Set<string>();
  if (!Array.isArray(rows) || rows.length > runsPageSize) throw new Error("Invalid run history");
  for (const row of rows) {
    if (
      !row ||
      row.channel_id !== channel ||
      typeof row.id !== "string" ||
      !row.id ||
      seen.has(row.id) ||
      typeof row.automatic !== "boolean" ||
      typeof row.attempted_at !== "string" ||
      !Number.isFinite(Date.parse(row.attempted_at)) ||
      typeof row.status !== "string" ||
      !Object.hasOwn(scheduleRunLabels, row.status) ||
      (row.thread_id !== undefined && (typeof row.thread_id !== "string" || !row.thread_id.trim()))
    )
      throw new Error("Invalid run history");
    seen.add(row.id);
  }
  return rows;
}

export type WorkflowStep = {
  name: string;
  message: string;
  needs_review?: boolean;
  timeout_ms?: number;
  branch?: number;
  output_join?: string[];
  output_fields?: WorkflowResultField[];
};
export type WorkflowTemplate = {
  workflow_id: string;
  workflow_name: string;
  steps: WorkflowStep[];
};
export type WorkflowRun = Omit<WorkflowTemplate, "steps"> &
  OwnedAutomation & {
    steps: (WorkflowStep & {
      id: string;
      status: string;
      error?: string;
      thread_id?: string;
      queue_nonce?: string;
    })[];
    status: string;
    thread_id?: string;
    started_at: string;
    pending_approval?: { step_id: string; thread_id?: string; title: string; details?: string };
  };

export const workflowTemplates: WorkflowTemplate[] = [
  {
    workflow_id: "review-and-ship",
    workflow_name: "Review & Ship",
    steps: [
      {
        name: "Prepare review summary",
        message: "Summarize recent changes and check test status before shipping.",
      },
      {
        name: "Prepare release",
        message: "Proceed with release notes and final verification.",
        needs_review: true,
      },
    ],
  },
  {
    workflow_id: "triage-issues",
    workflow_name: "Triage & Plan",
    steps: [
      {
        name: "Collect open issues",
        message: "List the highest-priority open bugs and propose a triage plan.",
      },
      {
        name: "Start implementation",
        message: "Implement the approved top-priority fix and add tests.",
        needs_review: true,
      },
    ],
  },
];

const schedules = (spaceId: string) => `/spaces/${encodeURIComponent(spaceId)}/schedules`;
const schedule = (spaceId: string, id: string) => `${schedules(spaceId)}/${encodeURIComponent(id)}`;
const runs = (spaceId: string) => `/spaces/${encodeURIComponent(spaceId)}/workflows/runs`;
function reviewedHeaders(version?: string) {
  if (!version || !/^[0-9a-f]{64}$/.test(version))
    throw new Error(
      "Refresh schedules to load a verified version. If this continues, update the server.",
    );
  return { "If-Match": '"' + version + '"' };
}

function write<T>(path: string, body: unknown, method = "POST", headers?: HeadersInit) {
  return spaceRequest<T>(path, { method, body: JSON.stringify(body), ...(headers && { headers }) });
}
export const hubAutomation = {
  async schedules(spaceId: string, signal?: AbortSignal) {
    return (
      (
        await spaceRequest<{ schedules: AutomationSchedule[] }>(schedules(spaceId), {
          signal,
          cache: "no-store",
        })
      ).schedules ?? []
    );
  },
  async save(spaceId: string, item: ScheduleDraft, id?: string, configVersion?: string) {
    const { name, channel_id, message, schedule: cadence, enabled, target_device_id } = item;
    return write<AutomationSchedule>(
      id ? schedule(spaceId, id) : schedules(spaceId),
      { name, channel_id, message, schedule: cadence, enabled, target_device_id },
      id ? "PATCH" : "POST",
      id ? reviewedHeaders(configVersion) : undefined,
    );
  },
  async remove(spaceId: string, id: string, configVersion?: string) {
    return spaceRequest(schedule(spaceId, id), {
      method: "DELETE",
      headers: reviewedHeaders(configVersion),
    });
  },
  async runNow(spaceId: string, id: string, configVersion?: string) {
    return write<{ thread_id: string }>(
      schedule(spaceId, id) + "/run",
      {},
      "POST",
      reviewedHeaders(configVersion),
    );
  },
  // Orca's automation-run-cancel ends the completion watch for one attempt.
  // It never interrupts the worker or changes future executions.
  async cancelRun(task: AutomationSchedule, run: ScheduleAttempt) {
    if (
      run.status !== "running" ||
      run.channel_id !== task.channel_id ||
      !run.thread_id ||
      ![task.space_id, task.id, run.id].every(
        (id) => id && id !== "." && id !== ".." && !/[/\\?#\s]/.test(id),
      )
    )
      throw new Error("Refresh run history before ending tracking.");
    const result = await write<ScheduleAttempt>(
      schedule(task.space_id, task.id) + "/runs/" + encodeURIComponent(run.id) + "/cancel",
      {},
      "POST",
      reviewedHeaders(task.config_version),
    );
    verifyAttempts([result], task.channel_id);
    if (
      result.id !== run.id ||
      result.thread_id !== run.thread_id ||
      result.automatic !== run.automatic ||
      result.attempted_at !== run.attempted_at ||
      result.status !== "canceled"
    )
      throw new Error("Couldn't confirm the selected run. Refresh run history.");
  },
  async scheduleRuns(
    spaceId: string,
    id: string,
    channel: string,
    version: string | undefined,
    signal: AbortSignal,
    before?: string,
  ) {
    signal.throwIfAborted();
    if (before !== undefined && !validAttempt(before)) throw new Error("Invalid run cursor.");
    const query = new URLSearchParams({ limit: String(runsPageSize), ...(before && { before }) });
    const page = await spaceRequest<{ runs: ScheduleAttempt[]; before?: string }>(
      schedule(spaceId, id) + "/runs?" + query,
      { headers: reviewedHeaders(version), signal, cache: "no-store" },
    );
    signal.throwIfAborted();
    const runs = verifyAttempts(page.runs, channel);
    if (
      page.before !== undefined &&
      (!validAttempt(page.before) || page.before === before || page.before !== runs.at(-1)?.id)
    )
      throw new Error("Invalid run cursor.");
    return { runs, before: page.before };
  },
  async scheduleAttempt(
    spaceId: string,
    id: string,
    channel: string,
    version: string,
    signal: AbortSignal,
    attempt: string,
  ) {
    signal.throwIfAborted();
    if (!validAttempt(attempt)) throw new Error("Invalid run.");
    const page = await spaceRequest<{ runs: ScheduleAttempt[] }>(
      schedule(spaceId, id) + "/runs?attempt=" + encodeURIComponent(attempt),
      { headers: reviewedHeaders(version), signal, cache: "no-store" },
    );
    signal.throwIfAborted();
    // Older servers can return their unpaged list. Never fall back to a
    // newer attempt, even if the selected one is missing from that list.
    return verifyAttempts(page.runs, channel).find((run) => run.id === attempt);
  },
  async workflows(spaceId: string, signal?: AbortSignal, depth = 1, verify?: () => void) {
    // Recheck every loaded page on focus. An older approval must disappear
    // just as quickly as a recent one when the reader loses channel access.
    const seen = new Set<string>();
    const rows: WorkflowRun[] = [];
    let before: string | undefined;
    let pages = 0;
    do {
      signal?.throwIfAborted();
      verify?.();
      const path = runs(spaceId) + (before ? "?before=" + encodeURIComponent(before) : "");
      const page = await spaceRequest<{ runs: WorkflowRun[]; before?: string }>(path, {
        signal,
        cache: "no-store",
      });
      verify?.();
      const batch = page.runs ?? [];
      if (
        !Array.isArray(batch) ||
        batch.length > 50 ||
        batch.some(
          (row) =>
            !row?.id || seen.has(row.id) || !Array.isArray(row.steps) || row.steps.length > 12,
        )
      ) {
        throw new Error("Invalid workflow history. Refresh to try again.");
      }
      for (const run of batch) {
        if (seen.has(run.id)) throw new Error("Duplicate workflow. Refresh to try again.");
        seen.add(run.id);
        rows.push(run);
      }
      before = page.before;
      if (
        before !== undefined &&
        (!before ||
          typeof before !== "string" ||
          before.length > 128 ||
          before !== batch.at(-1)?.id)
      )
        throw new Error("Invalid workflow cursor. Refresh to try again.");
      pages++;
    } while (before && pages < depth);
    return { rows, pages, more: !!before };
  },
  start(
    spaceId: string,
    channelId: string,
    hostId: string,
    template: WorkflowTemplate,
    attempt = crypto.randomUUID(),
  ) {
    return write<WorkflowRun>(
      runs(spaceId),
      {
        workflow_id: template.workflow_id,
        workflow_name: template.workflow_name,
        steps: template.steps.map(
          ({ name, message, needs_review, timeout_ms, branch, output_join, output_fields }) => ({
            name,
            message,
            needs_review,
            ...(timeout_ms !== undefined ? { timeout_ms } : {}),
            branch,
            output_join,
            output_fields,
          }),
        ),
        channel_id: channelId,
        target_device_id: hostId,
      },
      "POST",
      { "Idempotency-Key": attempt },
    );
  },
  decide(spaceId: string, id: string, stepId: string, approved: boolean, threadId?: string) {
    return write<WorkflowRun>(runs(spaceId) + "/" + encodeURIComponent(id) + "/approve", {
      approved,
      step_id: stepId,
      thread_id: threadId,
    });
  },
};

export function ownedBy(item: OwnedAutomation, spaceId: string, accountId: string) {
  return Boolean(item.id && item.space_id === spaceId && item.created_by === accountId);
}

export function sameSchedule(left: AutomationSchedule, right: AutomationSchedule) {
  return (
    left.id === right.id &&
    left.config_version === right.config_version &&
    left.name === right.name &&
    left.channel_id === right.channel_id &&
    left.message === right.message &&
    left.schedule === right.schedule &&
    left.enabled === right.enabled &&
    left.target_device_id === right.target_device_id
  );
}

export function workflowThreads(run: WorkflowRun) {
  const threads = new Map<number, string>();
  if (!run.steps.some((step) => step.branch !== undefined || step.thread_id !== undefined))
    return threads;
  if (run.thread_id || !run.target_device_id || run.steps.length > 12) return null;
  const used = new Set<string>();
  const ids = new Set<string>();
  for (const { id, branch, thread_id: thread } of run.steps) {
    if (!id || ids.has(id) || !branch || !validAttempt(thread)) return null;
    ids.add(id);
    if (branch === threads.size + 1 && !used.has(thread)) {
      threads.set(branch, thread);
      used.add(thread);
    } else if (branch !== threads.size || threads.get(branch) !== thread) return null;
  }
  return threads.size >= 2 ? threads : null;
}

export function reviewSteps(run: WorkflowRun) {
  const pending = run.pending_approval;
  if (run.status !== "waiting_approval" || !pending?.step_id) return [];
  const index = run.steps.findIndex(
    (step) => step.id === pending.step_id && step.status === "waiting_approval",
  );
  const step = run.steps[index];
  if (
    !step?.message ||
    step.message !== pending.details ||
    !workflowThreads(run) ||
    step.thread_id !== pending.thread_id ||
    (step.branch &&
      (!step.needs_review ||
        step.name !== pending.title ||
        run.steps.find((s) => s.status === "waiting_approval") !== step))
  )
    return [];
  const next = run.steps
    .slice(index + 1)
    .findIndex((s) => s.needs_review || s.branch !== step.branch);
  return run.steps.slice(index, next < 0 ? undefined : index + 1 + next);
}
