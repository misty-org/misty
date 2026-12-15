import { spaceRequest } from "@/features/spaces/api/api";

export type AutomationMode = "workflows" | "schedules";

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

export type WorkflowStep = { name: string; message: string; needs_review?: boolean };
export type WorkflowTemplate = {
  workflow_id: string;
  workflow_name: string;
  steps: WorkflowStep[];
};
export type WorkflowRun = Omit<WorkflowTemplate, "steps"> &
  OwnedAutomation & {
    steps: (WorkflowStep & { id: string; status: string; error?: string })[];
    status: string;
    thread_id?: string;
    started_at: string;
    pending_approval?: { step_id: string; title: string; details?: string };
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
  async workflows(spaceId: string, signal?: AbortSignal) {
    return (
      (await spaceRequest<{ runs: WorkflowRun[] }>(runs(spaceId), { signal, cache: "no-store" }))
        .runs ?? []
    );
  },
  start(spaceId: string, channelId: string, hostId: string, template: WorkflowTemplate) {
    return write<WorkflowRun>(runs(spaceId), {
      workflow_id: template.workflow_id,
      workflow_name: template.workflow_name,
      steps: template.steps.map(({ name, message, needs_review }) => ({
        name,
        message,
        needs_review,
      })),
      channel_id: channelId,
      target_device_id: hostId,
    });
  },
  decide(spaceId: string, id: string, stepId: string, approved: boolean) {
    return write<WorkflowRun>(runs(spaceId) + "/" + encodeURIComponent(id) + "/approve", {
      approved,
      step_id: stepId,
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

export function reviewSteps(run: WorkflowRun) {
  const pending = run.pending_approval;
  if (run.status !== "waiting_approval" || !pending?.step_id) return [];
  const index = run.steps.findIndex(
    (step) => step.id === pending.step_id && step.status === "waiting_approval",
  );
  if (index === -1 || !run.steps[index]?.message || run.steps[index].message !== pending.details)
    return [];
  const next = run.steps.slice(index + 1).findIndex((step) => step.needs_review);
  return run.steps.slice(index, next < 0 ? undefined : index + 1 + next);
}
