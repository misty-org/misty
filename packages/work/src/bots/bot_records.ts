import type {
  ApprovalDecisionValue,
  HostDurableBotDelegation,
  HostDurableBotSchedule,
  ScheduledRunOutcome,
} from "../host/host_types";

export type BotDelegationStatus =
  "accepted" | "running" | "needs_input" | "completed" | "failed" | "canceled" | "offline_blocked";

export interface BotDelegationApproval {
  requestId: string;
  tool: string;
  summary: string;
  status: "pending" | "decided";
  decision?: ApprovalDecisionValue;
}

export interface BotDelegationRecord {
  delegationId: string;
  botId: string;
  botHostDeviceId?: string;
  parentRequestId: string;
  childRequestId: string;
  runId: string;
  targetDeviceId: string;
  targetDeviceName: string;
  targetWorkspaceId: string;
  targetWorkspaceName: string;
  targetSessionId: string;
  provider: string;
  model?: string;
  location?: string;
  prompt: string;
  status: BotDelegationStatus;
  output: string;
  error?: string;
  pendingApprovals: BotDelegationApproval[];
  needsReview?: boolean;
  createdAt: number;
  updatedAt: number;
}

export type ScheduleMissedRunPolicy = "skip" | "run_once" | "catch_up";

export interface BotScheduleRecord {
  id: string;
  botId: string;
  botHostDeviceId?: string;
  name: string;
  prompt: string;
  cron: string;
  timezone: string;
  retryLimit: number;
  missedRunPolicy: ScheduleMissedRunPolicy;
  enabled: boolean;
  lastRunAt?: number;
  lastOutcome?: ScheduledRunOutcome;
  lastError?: string;
  createdAt: number;
  updatedAt: number;
}

export type BotScheduleInput = Pick<
  BotScheduleRecord,
  "name" | "prompt" | "cron" | "timezone" | "retryLimit" | "missedRunPolicy" | "enabled"
> & { id?: string };

export function fromDurableDelegation(
  raw: HostDurableBotDelegation,
  botHostDeviceId: string,
): BotDelegationRecord {
  return {
    delegationId: raw.delegation_id,
    botId: raw.bot_id,
    botHostDeviceId,
    parentRequestId: raw.parent_request_id,
    childRequestId: raw.child_request_id,
    runId: raw.run_id,
    targetDeviceId: raw.target_device_id,
    targetDeviceName: raw.target_device_name,
    targetWorkspaceId: raw.target_workspace_id,
    targetWorkspaceName: raw.target_workspace_name,
    targetSessionId: raw.target_session_id,
    provider: raw.provider,
    model: raw.model,
    location: raw.location,
    prompt: raw.prompt,
    status: raw.status,
    output: raw.output,
    error: raw.error,
    pendingApprovals: (raw.pending_approvals ?? []).map((a) => ({
      requestId: a.request_id,
      tool: a.tool,
      summary: a.summary,
      status: a.status,
      decision: a.decision,
    })),
    needsReview: raw.needs_review,
    createdAt: raw.created_at_ms,
    updatedAt: raw.updated_at_ms,
  };
}

export function fromDurableSchedule(
  raw: HostDurableBotSchedule,
  botHostDeviceId: string,
): BotScheduleRecord {
  return {
    id: raw.id,
    botId: raw.bot_id,
    botHostDeviceId,
    name: raw.name,
    prompt: raw.prompt,
    cron: raw.cron,
    timezone: raw.timezone,
    retryLimit: raw.retry_limit,
    missedRunPolicy: raw.missed_run_policy,
    enabled: raw.enabled,
    lastRunAt: raw.last_run_at_ms,
    lastOutcome: raw.last_outcome,
    lastError: raw.last_error,
    createdAt: raw.created_at_ms,
    updatedAt: raw.updated_at_ms,
  };
}

export function makeBotId(prefix: string): string {
  if (typeof crypto !== "undefined" && typeof crypto.randomUUID === "function") {
    return `${prefix}_${crypto.randomUUID().replace(/-/g, "").slice(0, 16)}`;
  }
  return `${prefix}_${Date.now().toString(36)}_${Math.random().toString(36).slice(2, 10)}`;
}

/** The records left once those one computer keeps for a Bot are taken out, before its current ones go in. */
export const recordsKeptElsewhere = <T extends { botId: string; botHostDeviceId?: string }>(
  records: Record<string, T>,
  botId: string,
  hostId: string,
): Record<string, T> =>
  Object.fromEntries(
    Object.entries(records).filter(
      ([, item]) => item.botId !== botId || item.botHostDeviceId !== hostId,
    ),
  );
