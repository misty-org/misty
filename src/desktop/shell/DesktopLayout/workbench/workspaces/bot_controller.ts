import { create } from "zustand";
import { apiRequest } from "@/api/client/request";
import {
  computerDevicesOf,
  useHostsStore,
  type HostStreamEvent,
  type HostStreamHandle,
  type HostSubscribeInitial,
} from "@/features/account/devices/remote_control";
import {
  hostBotDelegationAnswer,
  hostBotDelegationCancel,
  hostBotDelegationDispatch,
  hostBotDelegationEvent,
  hostBotScheduleDelete,
  hostBotScheduleEvaluate,
  hostBotScheduleSetEnabled,
  hostBotScheduleUpsert,
  hostBotStateGet,
  hostRemoteTurnAnswer,
  hostRemoteTurnStart,
  hostStopTurn,
  hostSubscribe,
  type ApprovalDecisionValue,
  type HostDurableBotDelegation,
  type HostDurableBotSchedule,
  type RequestAnswer,
} from "@/features/account/devices/host_transport";
import type {
  StructuredRunDescriptor,
  StructuredRunEvent,
} from "@/features/agents/conversations/view/structured_transcript_adapter";
import {
  useSessionRegistry,
  type AgentSession,
  type UnifiedSessionStatus,
} from "@/features/sessions";
import type { RemoteBotEntry } from "@/desktop/shell/DesktopLayout/workbench/bot_registry";

const STORAGE_KEY = "misty.bot-controller.v1";

export type BotRunLifecycleStatus =
  | "accepted"
  | "streaming"
  | "needs_input"
  | "completed"
  | "failed"
  | "canceled";

export interface BotThreadRun {
  run: StructuredRunDescriptor;
  requestId: string;
  events: StructuredRunEvent[];
  nextSeq: number;
  status: BotRunLifecycleStatus;
  persistedTurnSeq?: number;
}

export interface BotThreadState {
  botId: string;
  runs: BotThreadRun[];
  activeRunId: string | null;
}

export type BotDelegationStatus =
  | "accepted"
  | "running"
  | "needs_input"
  | "completed"
  | "failed"
  | "canceled"
  | "offline_blocked";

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
  targetDeviceId?: string;
  targetWorkspaceId?: string;
  completedOccurrenceIds: string[];
  lastRunAt?: number;
  lastOccurrenceId?: string;
  lastOutcome?: "completed" | "failed" | "skipped" | "running" | "needs_review";
  lastError?: string;
  createdAt: number;
  updatedAt: number;
}

export interface SyncedWorkspaceRef {
  workspaceId: string;
  name: string;
  deviceId: string;
  deviceName?: string;
  folder?: string;
}

export interface BotCatalogWorkspace {
  workspaceId: string;
  name: string;
  deviceId: string;
  deviceName: string;
  folder?: string;
  label: string;
}

export interface BotCatalogDevice {
  deviceId: string;
  name: string;
  online: boolean;
  remoteControl: boolean;
  shellOnly: boolean;
}

export interface BotCatalogSession {
  sessionId: string;
  workspaceId: string;
  workspaceName: string;
  deviceId: string;
  deviceName: string;
  agentName: string;
  provider: string;
  status: UnifiedSessionStatus;
  shellOnly: boolean;
}

export interface BotAuthorizedCatalog {
  workspaces: BotCatalogWorkspace[];
  devices: BotCatalogDevice[];
  sessions: BotCatalogSession[];
  memorySummary: {
    turnCount: number;
    delegationCount: number;
    activeScheduleCount: number;
  };
}

export interface DispatchDelegationInput {
  botId: string;
  /** Dedicated Bot computer C that owns authoritative delegation state. */
  botHostDeviceId?: string;
  parentRequestId: string;
  childRequestId?: string;
  targetDeviceId: string;
  targetDeviceName?: string;
  targetWorkspaceId: string;
  targetWorkspaceName: string;
  targetSessionId: string;
  provider: string;
  model?: string;
  location?: string;
  instructions?: string;
  prompt: string;
}

export interface MappedHostStructuredEvent {
  kind:
    | "running"
    | "text_delta"
    | "reasoning_delta"
    | "tool_call"
    | "approval_request"
    | "approval_decision"
    | "completed"
    | "failed"
    | "canceled";
  payload: Record<string, unknown>;
}

interface PersistedBotControllerSnapshot {
  threadsByBotId: Record<string, BotThreadState>;
  delegationsById: Record<string, BotDelegationRecord>;
  schedulesById: Record<string, BotScheduleRecord>;
}

function fromDurableDelegation(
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

function fromDurableSchedule(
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
    targetDeviceId: raw.target_device_id,
    targetWorkspaceId: raw.target_workspace_id,
    completedOccurrenceIds: raw.completed_occurrence_ids ?? [],
    lastRunAt: raw.last_run_at_ms,
    lastOccurrenceId: raw.last_occurrence_id,
    lastOutcome: raw.last_outcome,
    lastError: raw.last_error,
    createdAt: raw.created_at_ms,
    updatedAt: raw.updated_at_ms,
  };
}

function mirrorDelegationToServer(record: BotDelegationRecord): void {
  // Server receives ONLY routing/coordination metadata — never plaintext prompts or output.
  void apiRequest(`/me/bots/${encodeURIComponent(record.botId)}/delegations`, {
    method: "PUT",
    body: JSON.stringify({
      id: record.delegationId,
      parent_request_id: record.parentRequestId,
      child_request_id: record.childRequestId,
      child_device_id: record.targetDeviceId,
      child_workspace_id: record.targetWorkspaceId,
      child_session_id: record.targetSessionId,
      child_run_id: record.runId,
      status: record.status,
      error_code: record.status === "offline_blocked" ? "offline_blocked" : record.error ? "failed" : "",
      pending_approvals: record.pendingApprovals.map((a) => ({
        request_id: a.requestId,
        tool: a.tool,
        status: a.status,
        ...(a.decision ? { decision: a.decision } : {}),
      })),
      expected_revision: 0,
    }),
  }).catch(() => undefined);
}

import { upsertOwnerBotSchedule } from "@/features/sessions/bot_server_api";

function mirrorWorkflowToServer(record: BotScheduleRecord): void {
  // Server receives ONLY schedule routing metadata — never plaintext prompt text.
  void upsertOwnerBotSchedule({
    botId: record.botId,
    id: record.id,
    targetDeviceId: record.targetDeviceId || record.botHostDeviceId || "remote",
    targetWorkspaceId: record.targetWorkspaceId || `bot:${record.botId}`,
    name: record.name,
    scheduleCron: record.cron,
    timezone: record.timezone,
    retryLimit: record.retryLimit,
    missedRunPolicy: record.missedRunPolicy,
    enabled: record.enabled,
    expectedRevision: 0,
  }).catch(() => undefined);
}

const delegationStreams = new Map<string, HostStreamHandle<HostSubscribeInitial>>();

function makeId(prefix: string): string {
  if (typeof crypto !== "undefined" && typeof crypto.randomUUID === "function") {
    return `${prefix}_${crypto.randomUUID().replace(/-/g, "").slice(0, 16)}`;
  }
  return `${prefix}_${Date.now().toString(36)}_${Math.random().toString(36).slice(2, 10)}`;
}

// Local cache only for client thread UI recovery when offline; authoritative
// schedule, delegation, and approval state lives on dedicated Bot host C.
function readPersistedSnapshot(): PersistedBotControllerSnapshot {
  try {
    if (typeof localStorage === "undefined") {
      return { threadsByBotId: {}, delegationsById: {}, schedulesById: {} };
    }
    const raw = localStorage.getItem(STORAGE_KEY);
    if (!raw) return { threadsByBotId: {}, delegationsById: {}, schedulesById: {} };
    const parsed = JSON.parse(raw) as Partial<PersistedBotControllerSnapshot>;
    return {
      threadsByBotId:
        parsed.threadsByBotId && typeof parsed.threadsByBotId === "object"
          ? parsed.threadsByBotId
          : {},
      delegationsById:
        parsed.delegationsById && typeof parsed.delegationsById === "object"
          ? parsed.delegationsById
          : {},
      schedulesById:
        parsed.schedulesById && typeof parsed.schedulesById === "object"
          ? parsed.schedulesById
          : {},
    };
  } catch {
    return { threadsByBotId: {}, delegationsById: {}, schedulesById: {} };
  }
}

function writePersistedSnapshot(snapshot: PersistedBotControllerSnapshot): void {
  try {
    if (typeof localStorage === "undefined") return;
    localStorage.setItem(STORAGE_KEY, JSON.stringify(snapshot));
  } catch {
    // Ignore storage quota / private mode failures.
  }
}

function asRecord(value: unknown): Record<string, unknown> | null {
  return value && typeof value === "object" && !Array.isArray(value)
    ? (value as Record<string, unknown>)
    : null;
}

function asString(value: unknown): string | undefined {
  return typeof value === "string" ? value : undefined;
}

/**
 * Converts structured host stream events (`engine.output`, `engine.gate`,
 * `engine.granted`, `engine.closed`) into normalized D03 structured events.
 * Strictly ignores `terminal.*` and other non-structured byte streams.
 */
export function mapHostStreamEventToStructured(
  ev: HostStreamEvent,
  targetSessionId: string,
  targetRunId: string | undefined,
  ownerUserId: string,
): MappedHostStructuredEvent | null {
  if (ev.event === "terminal.state" || ev.event === "terminal.closed" || ev.event === "runs.changed") {
    return null;
  }

  if (ev.event === "run.interrupted") {
    if (!targetRunId || ev.run_id !== targetRunId) return null;
    return { kind: "canceled", payload: { reason: "interrupted" } };
  }

  if (ev.session !== targetSessionId) {
    return null;
  }
  if (targetRunId && "run_id" in ev && ev.run_id && ev.run_id !== targetRunId) {
    return null;
  }

  if (ev.event === "engine.gate") {
    const gate = asRecord(ev.gate) ?? {};
    const requestId =
      asString(ev.request_id) ||
      asString(gate.request_id) ||
      asString(gate.approval_id) ||
      asString(gate.id) ||
      (ev.ask !== undefined ? `ask_${ev.ask}` : makeId("apr"));
    const tool = asString(gate.tool) || asString(gate.kind) || "permission";
    const summary =
      asString(gate.summary) ||
      asString(gate.prompt) ||
      asString(gate.description) ||
      asString(gate.message) ||
      `Approve ${tool}`;
    return {
      kind: "approval_request",
      payload: {
        approval_id: requestId,
        tool,
        summary,
        owner_user_id: ownerUserId,
      },
    };
  }

  if (ev.event === "engine.granted") {
    const grant = asRecord(ev.grant) ?? {};
    const requestId =
      asString(ev.request_id) ||
      asString(grant.request_id) ||
      asString(grant.approval_id) ||
      asString(grant.id);
    if (!requestId) return null;
    const decision = asString(grant.decision) || "allow_once";
    return {
      kind: "approval_decision",
      payload: {
        approval_id: requestId,
        decision,
        actor_user_id: asString(grant.actor_user_id) || ownerUserId,
      },
    };
  }

  if (ev.event === "engine.closed") {
    const reason = (ev.reason ?? "").trim().toLowerCase();
    if (reason === "completed" || reason === "done" || reason === "ok") {
      return { kind: "completed", payload: {} };
    }
    if (reason === "canceled" || reason === "cancelled" || reason === "stopped") {
      return { kind: "canceled", payload: {} };
    }
    return {
      kind: "failed",
      payload: { error: ev.reason || "Remote engine session closed unexpectedly." },
    };
  }

  if (ev.event === "engine.output") {
    const raw = ev.output;
    if (typeof raw === "string") {
      return raw ? { kind: "text_delta", payload: { delta: raw } } : null;
    }
    const obj = asRecord(raw);
    if (!obj) return null;

    const eventType = (asString(obj.type) || asString(obj.kind) || "").toLowerCase();

    if (eventType === "item_upserted") {
      const data = asRecord(obj.data);
      if (!data) return null;
      const itemType = asString(data.type);
      if (itemType === "approval_request") {
        const answer = asRecord(data.answer);
        const requestId = asString(data.requestId) || asString(data.id) || makeId("apr");
        if (!answer) {
          return {
            kind: "approval_request",
            payload: {
              approval_id: requestId,
              tool: asString(data.kind) || "permission",
              summary: asString(data.prompt) || "Approval required",
              owner_user_id: ownerUserId,
            },
          };
        }
        return {
          kind: "approval_decision",
          payload: {
            approval_id: requestId,
            decision: asString(answer.decision) || "allow_once",
            actor_user_id: asString(answer.byUser) || ownerUserId,
          },
        };
      }
      if (itemType === "tool") {
        const status = asString(data.status);
        if (status === "completed" || status === "failed") {
          const outObj = asRecord(data.output);
          return {
            kind: "tool_call",
            payload: {
              item_id: asString(data.id) || makeId("tool"),
              tool: asString(data.name) || "tool",
              arguments: data.input ?? null,
              result: status === "failed" ? undefined : data.output,
              error:
                status === "failed"
                  ? asString(outObj?.content) || "Tool failed"
                  : undefined,
            },
          };
        }
        return null;
      }
      if (itemType === "reasoning") {
        const text = asString(data.text);
        return text ? { kind: "reasoning_delta", payload: { text } } : null;
      }
      if (itemType === "assistant_message") {
        const text = asString(data.text) || "";
        if (asString(data.status) === "completed") {
          return { kind: "completed", payload: { text } };
        }
        return text ? { kind: "text_delta", payload: { delta: text } } : null;
      }
      return null;
    }

    if (eventType === "item_delta") {
      const data = asRecord(obj.data);
      if (!data) return null;
      const chunk = asString(data.chunk) || asString(data.delta) || "";
      if (!chunk) return null;
      if (asString(data.field) === "reasoning") {
        return { kind: "reasoning_delta", payload: { delta: chunk } };
      }
      return { kind: "text_delta", payload: { delta: chunk } };
    }

    if (eventType === "running" || eventType === "invocation.started" || eventType === "started") {
      return {
        kind: "running",
        payload: {
          ...(asString(obj.provider) ? { provider: obj.provider } : {}),
          ...(asString(obj.model) ? { model: obj.model } : {}),
        },
      };
    }

    if (
      eventType === "text_delta" ||
      eventType === "response.delta" ||
      eventType === "assistant.delta" ||
      eventType === "delta"
    ) {
      const delta = asString(obj.delta) || asString(obj.text) || "";
      return delta ? { kind: "text_delta", payload: { delta } } : null;
    }

    if (eventType === "reasoning_delta" || eventType === "reasoning") {
      const delta = asString(obj.delta) || asString(obj.text) || "";
      return delta ? { kind: "reasoning_delta", payload: { delta } } : null;
    }

    if (eventType === "tool_call" || eventType === "tool") {
      return {
        kind: "tool_call",
        payload: {
          item_id: asString(obj.item_id) || asString(obj.id) || makeId("tool"),
          tool: asString(obj.tool) || asString(obj.name) || "tool",
          arguments: obj.arguments ?? obj.input ?? null,
          result: obj.result ?? obj.output,
          error: asString(obj.error),
        },
      };
    }

    if (eventType === "approval_request" || eventType === "approval") {
      const requestId =
        asString(obj.approval_id) || asString(obj.request_id) || makeId("apr");
      return {
        kind: "approval_request",
        payload: {
          approval_id: requestId,
          tool: asString(obj.tool) || "permission",
          summary:
            asString(obj.summary) ||
            asString(obj.description) ||
            asString(obj.message) ||
            "Approval required",
          owner_user_id: ownerUserId,
        },
      };
    }

    if (eventType === "approval_decision") {
      const requestId = asString(obj.approval_id) || asString(obj.request_id);
      if (!requestId) return null;
      return {
        kind: "approval_decision",
        payload: {
          approval_id: requestId,
          decision: asString(obj.decision) || "allow_once",
          actor_user_id: asString(obj.actor_user_id) || ownerUserId,
        },
      };
    }

    if (
      eventType === "completed" ||
      eventType === "turn.completed" ||
      eventType === "run.completed" ||
      eventType === "done"
    ) {
      const text = asString(obj.text) || asString(obj.reply) || "";
      return {
        kind: "completed",
        payload: {
          ...(text ? { text } : {}),
          ...(asString(obj.message_id) ? { message_id: obj.message_id } : {}),
        },
      };
    }

    if (eventType === "failed" || eventType === "invocation.failed" || eventType === "error") {
      return {
        kind: "failed",
        payload: {
          error: asString(obj.error) || asString(obj.message) || "Remote agent run failed.",
        },
      };
    }

    if (eventType === "canceled" || eventType === "cancelled" || eventType === "stopped") {
      return { kind: "canceled", payload: {} };
    }

    // Fallback: if output carries a text/delta field without a known type.
    const fallbackDelta = asString(obj.delta) || asString(obj.text);
    if (fallbackDelta) {
      return { kind: "text_delta", payload: { delta: fallbackDelta } };
    }
  }

  return null;
}

/**
 * Deterministic occurrence identifier so restarts or reconnects never execute
 * an already-completed scheduled occurrence twice.
 */
export function buildScheduleOccurrenceId(scheduleId: string, dueIso: string): string {
  return `${scheduleId}:${dueIso}`;
}

function matchCronField(expr: string, value: number, min: number, max: number): boolean {
  const trimmed = expr.trim();
  if (trimmed === "*") return true;
  for (const part of trimmed.split(",")) {
    const token = part.trim();
    if (!token) continue;
    if (token.startsWith("*/")) {
      const step = Number.parseInt(token.slice(2), 10);
      if (Number.isFinite(step) && step > 0 && (value - min) % step === 0) return true;
      continue;
    }
    if (token.includes("-")) {
      const [startStr, endStr] = token.split("-");
      const start = Number.parseInt(startStr ?? "", 10);
      const end = Number.parseInt(endStr ?? "", 10);
      if (
        Number.isFinite(start) &&
        Number.isFinite(end) &&
        value >= Math.max(min, start) &&
        value <= Math.min(max, end)
      ) {
        return true;
      }
      continue;
    }
    const exact = Number.parseInt(token, 10);
    if (Number.isFinite(exact) && exact === value) return true;
  }
  return false;
}

function matchesFiveFieldCron(cron: string, date: Date): boolean {
  const fields = cron.trim().split(/\s+/);
  if (fields.length !== 5) return false;
  const [minF, hourF, domF, monF, dowF] = fields as [string, string, string, string, string];
  return (
    matchCronField(minF, date.getUTCMinutes(), 0, 59) &&
    matchCronField(hourF, date.getUTCHours(), 0, 23) &&
    matchCronField(domF, date.getUTCDate(), 1, 31) &&
    matchCronField(monF, date.getUTCMonth() + 1, 1, 12) &&
    matchCronField(dowF, date.getUTCDay(), 0, 6)
  );
}

/**
 * Computes due ISO minute timestamps (UTC, truncated to minute) in `(fromMs, nowMs]`
 * honoring the schedule's `missedRunPolicy`.
 */
export function computeDueOccurrences(
  schedule: BotScheduleRecord,
  fromMs: number,
  nowMs: number,
): string[] {
  if (!schedule.enabled || nowMs <= fromMs) return [];
  const startMinute = Math.floor(fromMs / 60_000) * 60_000 + 60_000;
  const endMinute = Math.floor(nowMs / 60_000) * 60_000;
  // Cap scan window to 24h (1440 minutes) to keep evaluation fast and deterministic.
  const clampedStart = Math.max(startMinute, endMinute - 1440 * 60_000);
  const due: string[] = [];
  for (let t = clampedStart; t <= endMinute; t += 60_000) {
    const dt = new Date(t);
    if (matchesFiveFieldCron(schedule.cron, dt)) {
      due.push(dt.toISOString());
    }
  }
  if (due.length === 0) return [];
  if (schedule.missedRunPolicy === "skip") {
    const currentMinuteIso = new Date(endMinute).toISOString();
    return due.includes(currentMinuteIso) ? [currentMinuteIso] : [];
  }
  if (schedule.missedRunPolicy === "run_once") {
    return [due[due.length - 1]!];
  }
  return due;
}

/**
 * Account-wide authorized catalog discovery for a Bot.
 * - Preserves distinct IDs for same-named workspaces across different devices
 *   (e.g. `"Orbit"` on Device A vs `"Orbit"` on Device B).
 * - Resolves online remote computers (`computerDevicesOf(hosts)`).
 * - Resolves active agent sessions (`useSessionRegistry`).
 * - Labels shell-only targets separately so Bots never confuse raw SSH/PTY shells
 *   with structured agent workspaces.
 */
export function discoverBotCatalog(input: {
  account: string;
  botId?: string;
  hosts?: ReturnType<typeof useHostsStore.getState>["devices"];
  sessions?: AgentSession[];
  syncedWorkspaces?: readonly SyncedWorkspaceRef[];
}): BotAuthorizedCatalog {
  const hosts = input.hosts ?? useHostsStore.getState().devices;
  const computers = computerDevicesOf(hosts);
  const deviceNameById = new Map<string, string>();
  const devices: BotCatalogDevice[] = computers.map((host) => {
    const name = host.name?.trim() || host.id;
    deviceNameById.set(host.id, name);
    return {
      deviceId: host.id,
      name,
      online: Boolean(host.online),
      remoteControl: Boolean(host.remote_control),
      shellOnly: false,
    };
  });

  const rawSessions =
    input.sessions ??
    Object.values(useSessionRegistry.getState().sessionsById).filter(
      (s) => !s.archived && (!input.account || s.account === input.account),
    );

  const sessions: BotCatalogSession[] = rawSessions
    .filter((s) => !s.archived)
    .map((s) => {
      const isShellOnly =
        s.bindings.length > 0 &&
        s.bindings.every((b) => b.kind === "herdr_pty") &&
        !s.provider;
      return {
        sessionId: s.sessionId,
        workspaceId: s.workspaceId,
        workspaceName: s.workspaceName,
        deviceId: s.activeDeviceId,
        deviceName: s.activeDeviceName || deviceNameById.get(s.activeDeviceId) || s.activeDeviceId,
        agentName: s.agentName,
        provider: s.provider,
        status: s.status,
        shellOnly: isShellOnly,
      };
    });

  // Preserve distinct `(workspaceId, deviceId)` entries; never collapse same-named workspaces!
  const workspaceMap = new Map<string, BotCatalogWorkspace>();
  for (const ws of input.syncedWorkspaces ?? []) {
    const key = `${ws.deviceId}::${ws.workspaceId}`;
    const deviceName = ws.deviceName?.trim() || deviceNameById.get(ws.deviceId) || ws.deviceId;
    workspaceMap.set(key, {
      workspaceId: ws.workspaceId,
      name: ws.name,
      deviceId: ws.deviceId,
      deviceName,
      folder: ws.folder,
      label: `${ws.name} (${deviceName})`,
    });
  }
  for (const sess of sessions) {
    if (sess.workspaceId.startsWith("bot:")) continue;
    const key = `${sess.deviceId}::${sess.workspaceId}`;
    if (!workspaceMap.has(key)) {
      workspaceMap.set(key, {
        workspaceId: sess.workspaceId,
        name: sess.workspaceName,
        deviceId: sess.deviceId,
        deviceName: sess.deviceName,
        label: `${sess.workspaceName} (${sess.deviceName})`,
      });
    }
  }

  const controllerState = useBotControllerStore.getState();
  const turnCount = input.botId
    ? (controllerState.threadsByBotId[input.botId]?.runs.length ?? 0)
    : 0;
  const delegationCount = input.botId
    ? Object.values(controllerState.delegationsById).filter((d) => d.botId === input.botId).length
    : Object.keys(controllerState.delegationsById).length;
  const activeScheduleCount = input.botId
    ? Object.values(controllerState.schedulesById).filter(
        (s) => s.botId === input.botId && s.enabled,
      ).length
    : Object.values(controllerState.schedulesById).filter((s) => s.enabled).length;

  return {
    workspaces: [...workspaceMap.values()],
    devices,
    sessions,
    memorySummary: {
      turnCount,
      delegationCount,
      activeScheduleCount,
    },
  };
}

interface BotControllerStoreState {
  threadsByBotId: Record<string, BotThreadState>;
  delegationsById: Record<string, BotDelegationRecord>;
  schedulesById: Record<string, BotScheduleRecord>;
  reconciledAfterRestartByBotId: Record<string, boolean>;

  syncFromBotHost: (botId: string, botHostDeviceId: string) => Promise<void>;
  hydrateFromStorage: () => void;
  resetAll: () => void;

  // Bot main thread lifecycle
  seedBotRuns: (botId: string, runs: BotThreadRun[]) => void;
  startBotRun: (botId: string, run: StructuredRunDescriptor, requestId: string) => BotThreadRun;
  rekeyBotRun: (botId: string, fromRunId: string, toRunId: string) => void;
  appendBotEvent: (
    botId: string,
    runId: string,
    kind: string,
    payload: Record<string, unknown>,
    opts?: { status?: BotRunLifecycleStatus; clearActive?: boolean },
  ) => void;
  markBotRunPersisted: (botId: string, runId: string, turnSeq: number) => void;

  // Cross-device delegation
  dispatchDelegation: (input: DispatchDelegationInput) => Promise<BotDelegationRecord>;
  handleDelegationStreamEvent: (delegationId: string, ev: HostStreamEvent) => void;
  answerDelegationApproval: (
    delegationId: string,
    requestId: string,
    decision: ApprovalDecisionValue,
    note?: string,
  ) => Promise<void>;
  cancelDelegation: (delegationId: string) => Promise<void>;
  listDelegations: (botId: string) => BotDelegationRecord[];

  // Recurring schedules (authoritative on Bot host C when botHostDeviceId is set)
  upsertSchedule: (
    input: Omit<
      BotScheduleRecord,
      "id" | "completedOccurrenceIds" | "createdAt" | "updatedAt"
    > & {
      id?: string;
      completedOccurrenceIds?: string[];
    },
  ) => BotScheduleRecord;
  setScheduleEnabled: (scheduleId: string, enabled: boolean) => void;
  deleteSchedule: (scheduleId: string) => void;
  listSchedules: (botId: string) => BotScheduleRecord[];
  evaluateDueSchedulesOnHost: (
    botId: string,
    botHostDeviceId: string,
  ) => Promise<Array<{ scheduleId: string; occurrenceId: string; executed: boolean }>>;
  triggerScheduleOccurrence: (
    scheduleId: string,
    dueIso: string,
    executor: (
      schedule: BotScheduleRecord,
      occurrenceId: string,
      dueIso: string,
    ) => Promise<void>,
  ) => Promise<{ executed: boolean; occurrenceId: string; skippedReason?: string }>;
  evaluateDueSchedules: (
    botId: string,
    fromMs: number,
    nowMs: number,
    executor: (
      schedule: BotScheduleRecord,
      occurrenceId: string,
      dueIso: string,
    ) => Promise<void>,
  ) => Promise<Array<{ scheduleId: string; occurrenceId: string; executed: boolean }>>;
}

function persistStore(state: Pick<BotControllerStoreState, "threadsByBotId" | "delegationsById" | "schedulesById">) {
  writePersistedSnapshot({
    threadsByBotId: state.threadsByBotId,
    delegationsById: state.delegationsById,
    schedulesById: state.schedulesById,
  });
}

function closeDelegationStream(delegationId: string) {
  const handle = delegationStreams.get(delegationId);
  if (handle) {
    delegationStreams.delete(delegationId);
    handle.close();
  }
}

const initialSnapshot = readPersistedSnapshot();

export const useBotControllerStore = create<BotControllerStoreState>((set, get) => ({
  threadsByBotId: initialSnapshot.threadsByBotId,
  delegationsById: initialSnapshot.delegationsById,
  schedulesById: initialSnapshot.schedulesById,
  reconciledAfterRestartByBotId: {},

  async syncFromBotHost(botId, botHostDeviceId) {
    if (!botId || !botHostDeviceId) return;
    const snap = await hostBotStateGet(botHostDeviceId, botId);
    set((state) => {
      const nextDelegations = { ...state.delegationsById };
      for (const item of snap.delegations ?? []) {
        const mapped = fromDurableDelegation(item, botHostDeviceId);
        nextDelegations[mapped.delegationId] = mapped;
      }
      const nextSchedules = { ...state.schedulesById };
      for (const sched of snap.schedules ?? []) {
        const mapped = fromDurableSchedule(sched, botHostDeviceId);
        nextSchedules[mapped.id] = mapped;
      }
      return {
        delegationsById: nextDelegations,
        schedulesById: nextSchedules,
        reconciledAfterRestartByBotId: {
          ...state.reconciledAfterRestartByBotId,
          [botId]: Boolean(snap.reconciled_after_restart),
        },
      };
    });
  },

  hydrateFromStorage() {
    const snap = readPersistedSnapshot();
    set({
      threadsByBotId: snap.threadsByBotId,
      delegationsById: snap.delegationsById,
      schedulesById: snap.schedulesById,
    });
  },

  resetAll() {
    for (const id of [...delegationStreams.keys()]) {
      closeDelegationStream(id);
    }
    const empty: PersistedBotControllerSnapshot = {
      threadsByBotId: {},
      delegationsById: {},
      schedulesById: {},
    };
    set(empty);
    writePersistedSnapshot(empty);
  },

  seedBotRuns(botId, runs) {
    set((state) => {
      const existing = state.threadsByBotId[botId];
      if (existing && existing.runs.length > 0) return state;
      const next: BotControllerStoreState["threadsByBotId"] = {
        ...state.threadsByBotId,
        [botId]: {
          botId,
          runs,
          activeRunId: null,
        },
      };
      persistStore({ ...state, threadsByBotId: next });
      return { threadsByBotId: next };
    });
  },

  startBotRun(botId, run, requestId) {
    const nowIso = run.created_at ?? new Date().toISOString();
    const existingThread = get().threadsByBotId[botId];
    const duplicate = existingThread?.runs.find((r) => r.requestId === requestId);
    if (duplicate) return duplicate;

    const acceptedEvent: StructuredRunEvent = {
      run_id: run.id,
      seq: 1,
      kind: "accepted",
      timestamp: nowIso,
      payload: { request_id: requestId },
    };
    const entry: BotThreadRun = {
      run: { ...run, request_id: requestId, created_at: nowIso },
      requestId,
      events: [acceptedEvent],
      nextSeq: 2,
      status: "accepted",
    };

    set((state) => {
      const current = state.threadsByBotId[botId] ?? { botId, runs: [], activeRunId: null };
      const nextThreads: Record<string, BotThreadState> = {
        ...state.threadsByBotId,
        [botId]: {
          ...current,
          runs: [...current.runs, entry],
          activeRunId: run.id,
        },
      };
      persistStore({ ...state, threadsByBotId: nextThreads });
      return { threadsByBotId: nextThreads };
    });
    return entry;
  },

  rekeyBotRun(botId, fromRunId, toRunId) {
    if (!fromRunId || !toRunId || fromRunId === toRunId) return;
    set((state) => {
      const current = state.threadsByBotId[botId];
      if (!current) return state;
      const nextRuns = current.runs.map((entry) =>
        entry.run.id === fromRunId
          ? {
              ...entry,
              run: { ...entry.run, id: toRunId },
              events: entry.events.map((ev) => ({ ...ev, run_id: toRunId })),
            }
          : entry,
      );
      const nextThreads = {
        ...state.threadsByBotId,
        [botId]: {
          ...current,
          runs: nextRuns,
          activeRunId: current.activeRunId === fromRunId ? toRunId : current.activeRunId,
        },
      };
      persistStore({ ...state, threadsByBotId: nextThreads });
      return { threadsByBotId: nextThreads };
    });
  },

  appendBotEvent(botId, runId, kind, payload, opts) {
    const timestamp = new Date().toISOString();
    set((state) => {
      const current = state.threadsByBotId[botId];
      if (!current) return state;
      let matched = false;
      const nextRuns = current.runs.map((entry) => {
        if (entry.run.id !== runId) return entry;
        matched = true;
        const event: StructuredRunEvent = {
          run_id: runId,
          seq: entry.nextSeq,
          kind,
          timestamp,
          payload,
        };
        const inferredStatus: BotRunLifecycleStatus =
          opts?.status ??
          (kind === "approval_request"
            ? "needs_input"
            : kind === "completed"
              ? "completed"
              : kind === "failed"
                ? "failed"
                : kind === "canceled"
                  ? "canceled"
                  : kind === "running" || kind === "text_delta" || kind === "approval_decision"
                    ? "streaming"
                    : entry.status);
        return {
          ...entry,
          events: [...entry.events, event],
          nextSeq: entry.nextSeq + 1,
          status: inferredStatus,
        };
      });
      if (!matched) return state;
      const isTerminal = kind === "completed" || kind === "failed" || kind === "canceled";
      const nextThreads = {
        ...state.threadsByBotId,
        [botId]: {
          ...current,
          runs: nextRuns,
          activeRunId:
            (opts?.clearActive || isTerminal) && current.activeRunId === runId
              ? null
              : current.activeRunId,
        },
      };
      persistStore({ ...state, threadsByBotId: nextThreads });
      return { threadsByBotId: nextThreads };
    });
  },

  markBotRunPersisted(botId, runId, turnSeq) {
    set((state) => {
      const current = state.threadsByBotId[botId];
      if (!current) return state;
      const nextRuns = current.runs.map((entry) =>
        entry.run.id === runId ? { ...entry, persistedTurnSeq: turnSeq } : entry,
      );
      const nextThreads = {
        ...state.threadsByBotId,
        [botId]: { ...current, runs: nextRuns },
      };
      persistStore({ ...state, threadsByBotId: nextThreads });
      return { threadsByBotId: nextThreads };
    });
  },

  async dispatchDelegation(input) {
    const childRequestId =
      input.childRequestId?.trim() ||
      `del_${input.parentRequestId}_${input.targetDeviceId}_${input.targetWorkspaceId}`;

    // Idempotent: never dispatch duplicate child run for the same childRequestId.
    const existing = Object.values(get().delegationsById).find(
      (d) =>
        d.botId === input.botId &&
        d.parentRequestId === input.parentRequestId &&
        d.childRequestId === childRequestId,
    );
    if (existing) {
      return existing;
    }

    const now = Date.now();
    const delegationId = makeId("dlg");
    const runId = makeId("drun");
    const hosts = computerDevicesOf(useHostsStore.getState().devices);
    const targetHost = hosts.find((h) => h.id === input.targetDeviceId);
    const targetDeviceName = input.targetDeviceName?.trim() || targetHost?.name || input.targetDeviceId;
    const isOnline = Boolean(targetHost?.online && targetHost?.remote_control);

    // If target device is offline or revoked, record offline_blocked cleanly with NO fallback.
    if (!isOnline) {
      let blockedRecord: BotDelegationRecord = {
        delegationId,
        botId: input.botId,
        botHostDeviceId: input.botHostDeviceId,
        parentRequestId: input.parentRequestId,
        childRequestId,
        runId,
        targetDeviceId: input.targetDeviceId,
        targetDeviceName,
        targetWorkspaceId: input.targetWorkspaceId,
        targetWorkspaceName: input.targetWorkspaceName,
        targetSessionId: input.targetSessionId,
        provider: input.provider,
        model: input.model,
        location: input.location,
        prompt: input.prompt,
        status: "offline_blocked",
        output: "",
        error: `Target device "${targetDeviceName}" is offline or remote control is disabled. No fallback device was used.`,
        pendingApprovals: [],
        createdAt: now,
        updatedAt: now,
      };
      if (input.botHostDeviceId) {
        const durable = await hostBotDelegationDispatch(input.botHostDeviceId, {
          delegation_id: delegationId,
          bot_id: input.botId,
          parent_request_id: input.parentRequestId,
          child_request_id: childRequestId,
          run_id: runId,
          target_device_id: input.targetDeviceId,
          target_device_name: targetDeviceName,
          target_workspace_id: input.targetWorkspaceId,
          target_workspace_name: input.targetWorkspaceName,
          target_session_id: input.targetSessionId,
          provider: input.provider,
          model: input.model,
          location: input.location,
          prompt: input.prompt,
          target_online: false,
          target_revoked: !targetHost,
        }).catch(() => null);
        if (durable?.delegation) {
          blockedRecord = fromDurableDelegation(durable.delegation, input.botHostDeviceId);
        }
      }
      mirrorDelegationToServer(blockedRecord);
      set((state) => {
        const next = { ...state.delegationsById, [blockedRecord.delegationId]: blockedRecord };
        persistStore({ ...state, delegationsById: next });
        return { delegationsById: next };
      });
      return blockedRecord;
    }

    // Persist delegation durably on Bot host C BEFORE calling hostRemoteTurnStart (idempotent recovery).
    let initialRecord: BotDelegationRecord = {
      delegationId,
      botId: input.botId,
      botHostDeviceId: input.botHostDeviceId,
      parentRequestId: input.parentRequestId,
      childRequestId,
      runId,
      targetDeviceId: input.targetDeviceId,
      targetDeviceName,
      targetWorkspaceId: input.targetWorkspaceId,
      targetWorkspaceName: input.targetWorkspaceName,
      targetSessionId: input.targetSessionId,
      provider: input.provider,
      model: input.model,
      location: input.location,
      prompt: input.prompt,
      status: "accepted",
      output: "",
      pendingApprovals: [],
      createdAt: now,
      updatedAt: now,
    };

    if (input.botHostDeviceId) {
      const durable = await hostBotDelegationDispatch(input.botHostDeviceId, {
        delegation_id: delegationId,
        bot_id: input.botId,
        parent_request_id: input.parentRequestId,
        child_request_id: childRequestId,
        run_id: runId,
        target_device_id: input.targetDeviceId,
        target_device_name: targetDeviceName,
        target_workspace_id: input.targetWorkspaceId,
        target_workspace_name: input.targetWorkspaceName,
        target_session_id: input.targetSessionId,
        provider: input.provider,
        model: input.model,
        location: input.location,
        prompt: input.prompt,
        target_online: true,
        target_revoked: false,
      }).catch(() => null);
      if (durable?.delegation) {
        initialRecord = fromDurableDelegation(durable.delegation, input.botHostDeviceId);
        if (durable.idempotent_replay) {
          set((state) => ({
            delegationsById: {
              ...state.delegationsById,
              [initialRecord.delegationId]: initialRecord,
            },
          }));
          return initialRecord;
        }
      }
    }
    mirrorDelegationToServer(initialRecord);

    set((state) => {
      const next = { ...state.delegationsById, [delegationId]: initialRecord };
      persistStore({ ...state, delegationsById: next });
      return { delegationsById: next };
    });

    // Subscribe to target device structured events before dispatching the turn.
    try {
      const handle = await hostSubscribe(input.targetDeviceId, {
        onData: (ev) => {
          get().handleDelegationStreamEvent(delegationId, ev);
        },
        onClose: (reason) => {
          delegationStreams.delete(delegationId);
          const current = get().delegationsById[delegationId];
          if (
            current &&
            (current.status === "accepted" ||
              current.status === "running" ||
              current.status === "needs_input")
          ) {
            set((state) => {
              const latest = state.delegationsById[delegationId];
              if (!latest) return state;
              const updated: BotDelegationRecord = {
                ...latest,
                status: "failed",
                error: reason || "Stream closed before delegation completed.",
                updatedAt: Date.now(),
              };
              const next = { ...state.delegationsById, [delegationId]: updated };
              persistStore({ ...state, delegationsById: next });
              return { delegationsById: next };
            });
          }
        },
      });
      delegationStreams.set(delegationId, handle);
    } catch {
      // Allow hostRemoteTurnStart to surface the transport error cleanly.
    }

    try {
      const ack = await hostRemoteTurnStart(input.targetDeviceId, {
        session: input.targetSessionId,
        run_id: runId,
        request_id: childRequestId,
        client_message_id: childRequestId,
        provider: input.provider,
        model: input.model,
        location: input.location,
        instructions: input.instructions,
        prompt: input.prompt,
      });

      if (!ack.accepted) {
        closeDelegationStream(delegationId);
        set((state) => {
          const latest = state.delegationsById[delegationId];
          if (!latest) return state;
          const updated: BotDelegationRecord = {
            ...latest,
            status: "failed",
            error: ack.message || "Target worker rejected delegated turn.",
            updatedAt: Date.now(),
          };
          const next = { ...state.delegationsById, [delegationId]: updated };
          persistStore({ ...state, delegationsById: next });
          return { delegationsById: next };
        });
      } else if (ack.run_id && ack.run_id !== runId) {
        set((state) => {
          const latest = state.delegationsById[delegationId];
          if (!latest) return state;
          const updated: BotDelegationRecord = {
            ...latest,
            runId: ack.run_id,
            updatedAt: Date.now(),
          };
          const next = { ...state.delegationsById, [delegationId]: updated };
          persistStore({ ...state, delegationsById: next });
          return { delegationsById: next };
        });
      }
    } catch (cause) {
      closeDelegationStream(delegationId);
      const message = cause instanceof Error ? cause.message : String(cause);
      set((state) => {
        const latest = state.delegationsById[delegationId];
        if (!latest) return state;
        const updated: BotDelegationRecord = {
          ...latest,
          status: "failed",
          error: message,
          updatedAt: Date.now(),
        };
        const next = { ...state.delegationsById, [delegationId]: updated };
        persistStore({ ...state, delegationsById: next });
        return { delegationsById: next };
      });
    }

    return get().delegationsById[delegationId] ?? initialRecord;
  },

  handleDelegationStreamEvent(delegationId, ev) {
    const current = get().delegationsById[delegationId];
    if (!current) return;
    if (
      current.status === "completed" ||
      current.status === "failed" ||
      current.status === "canceled" ||
      current.status === "offline_blocked"
    ) {
      return;
    }

    const mapped = mapHostStreamEventToStructured(
      ev,
      current.targetSessionId,
      current.runId,
      current.botId,
    );
    if (!mapped) return;

    set((state) => {
      const latest = state.delegationsById[delegationId];
      if (!latest) return state;
      let nextRecord: BotDelegationRecord = { ...latest, updatedAt: Date.now() };

      switch (mapped.kind) {
        case "running": {
          nextRecord.status = "running";
          break;
        }
        case "text_delta": {
          const delta = asString(mapped.payload.delta) ?? "";
          nextRecord.status = "running";
          nextRecord.output = `${latest.output}${delta}`;
          break;
        }
        case "approval_request": {
          const requestId = asString(mapped.payload.approval_id) ?? makeId("apr");
          const tool = asString(mapped.payload.tool) ?? "permission";
          const summary = asString(mapped.payload.summary) ?? "Approval required";
          const already = latest.pendingApprovals.some((a) => a.requestId === requestId);
          nextRecord.status = "needs_input";
          nextRecord.pendingApprovals = already
            ? latest.pendingApprovals
            : [
                ...latest.pendingApprovals,
                { requestId, tool, summary, status: "pending" },
              ];
          break;
        }
        case "approval_decision": {
          const requestId = asString(mapped.payload.approval_id);
          const decision = (asString(mapped.payload.decision) ?? "allow_once") as ApprovalDecisionValue;
          nextRecord.pendingApprovals = latest.pendingApprovals.map((a) =>
            a.requestId === requestId ? { ...a, status: "decided", decision } : a,
          );
          if (nextRecord.pendingApprovals.every((a) => a.status === "decided")) {
            nextRecord.status = "running";
          }
          break;
        }
        case "completed": {
          const text = asString(mapped.payload.text);
          nextRecord.status = "completed";
          if (text) nextRecord.output = text;
          closeDelegationStream(delegationId);
          break;
        }
        case "failed": {
          nextRecord.status = "failed";
          nextRecord.error = asString(mapped.payload.error) || "Delegated run failed.";
          closeDelegationStream(delegationId);
          break;
        }
        case "canceled": {
          nextRecord.status = "canceled";
          closeDelegationStream(delegationId);
          break;
        }
        default:
          break;
      }

      const next = { ...state.delegationsById, [delegationId]: nextRecord };
      persistStore({ ...state, delegationsById: next });
      return { delegationsById: next };
    });

    const latestAfter = get().delegationsById[delegationId];
    if (latestAfter?.botHostDeviceId) {
      void hostBotDelegationEvent(latestAfter.botHostDeviceId, {
        delegation_id: delegationId,
        kind: mapped.kind,
        payload: mapped.payload,
      }).catch(() => undefined);
    }
    if (latestAfter && (mapped.kind === "approval_request" || mapped.kind === "completed" || mapped.kind === "failed" || mapped.kind === "canceled")) {
      mirrorDelegationToServer(latestAfter);
    }
  },

  async answerDelegationApproval(delegationId, requestId, decision, note) {
    const delegation = get().delegationsById[delegationId];
    if (!delegation) return;
    if (delegation.botHostDeviceId) {
      await hostBotDelegationAnswer(delegation.botHostDeviceId, {
        delegation_id: delegationId,
        request_id: requestId,
        decision,
        note: note?.trim() || undefined,
      });
    }
    const answer: RequestAnswer = {
      kind: "approval",
      answer: note?.trim() ? { decision, note: note.trim() } : { decision },
    };
    await hostRemoteTurnAnswer(delegation.targetDeviceId, {
      session: delegation.targetSessionId,
      request_id: requestId,
      answer,
    });

    set((state) => {
      const latest = state.delegationsById[delegationId];
      if (!latest) return state;
      const updatedApprovals = latest.pendingApprovals.map((a) =>
        a.requestId === requestId ? { ...a, status: "decided" as const, decision } : a,
      );
      const allDecided = updatedApprovals.every((a) => a.status === "decided");
      const nextStatus: BotDelegationStatus =
        decision === "deny" || decision === "deny_with_note" || decision === "cancel"
          ? "canceled"
          : allDecided
            ? "running"
            : latest.status;
      if (nextStatus === "canceled") {
        closeDelegationStream(delegationId);
      }
      const updated: BotDelegationRecord = {
        ...latest,
        pendingApprovals: updatedApprovals,
        status: nextStatus,
        updatedAt: Date.now(),
      };
      const next = { ...state.delegationsById, [delegationId]: updated };
      persistStore({ ...state, delegationsById: next });
      return { delegationsById: next };
    });
  },

  async cancelDelegation(delegationId) {
    const delegation = get().delegationsById[delegationId];
    if (!delegation) return;
    closeDelegationStream(delegationId);
    if (delegation.botHostDeviceId) {
      await hostBotDelegationCancel(delegation.botHostDeviceId, delegationId).catch(() => undefined);
    }
    await hostStopTurn(delegation.targetDeviceId, {
      session: delegation.targetSessionId,
      run_id: delegation.runId,
    }).catch(() => undefined);

    set((state) => {
      const latest = state.delegationsById[delegationId];
      if (!latest) return state;
      const updated: BotDelegationRecord = {
        ...latest,
        status: "canceled",
        updatedAt: Date.now(),
      };
      const next = { ...state.delegationsById, [delegationId]: updated };
      persistStore({ ...state, delegationsById: next });
      return { delegationsById: next };
    });
  },

  listDelegations(botId) {
    return Object.values(get().delegationsById)
      .filter((d) => d.botId === botId)
      .sort((a, b) => b.createdAt - a.createdAt);
  },

  upsertSchedule(input) {
    const now = Date.now();
    const existing = input.id ? get().schedulesById[input.id] : undefined;
    const record: BotScheduleRecord = {
      id: input.id || makeId("sched"),
      botId: input.botId,
      botHostDeviceId: input.botHostDeviceId ?? existing?.botHostDeviceId,
      name: input.name.trim(),
      prompt: input.prompt.trim(),
      cron: input.cron.trim(),
      timezone: input.timezone.trim() || "UTC",
      retryLimit: Math.max(0, Math.floor(input.retryLimit)),
      missedRunPolicy: input.missedRunPolicy,
      enabled: input.enabled,
      targetDeviceId: input.targetDeviceId ?? existing?.targetDeviceId,
      targetWorkspaceId: input.targetWorkspaceId ?? existing?.targetWorkspaceId,
      completedOccurrenceIds:
        input.completedOccurrenceIds ?? existing?.completedOccurrenceIds ?? [],
      lastRunAt: input.lastRunAt ?? existing?.lastRunAt,
      lastOccurrenceId: input.lastOccurrenceId ?? existing?.lastOccurrenceId,
      lastOutcome: input.lastOutcome ?? existing?.lastOutcome,
      lastError: input.lastError ?? existing?.lastError,
      createdAt: existing?.createdAt ?? now,
      updatedAt: now,
    };

    set((state) => {
      const next = { ...state.schedulesById, [record.id]: record };
      return { schedulesById: next };
    });

    if (record.botHostDeviceId) {
      void hostBotScheduleUpsert(record.botHostDeviceId, {
        id: record.id,
        bot_id: record.botId,
        name: record.name,
        prompt: record.prompt,
        cron: record.cron,
        timezone: record.timezone,
        retry_limit: record.retryLimit,
        missed_run_policy: record.missedRunPolicy,
        enabled: record.enabled,
        target_device_id: record.targetDeviceId,
        target_workspace_id: record.targetWorkspaceId,
      }).catch(() => undefined);
      mirrorWorkflowToServer(record);
    }
    return record;
  },

  setScheduleEnabled(scheduleId, enabled) {
    const existing = get().schedulesById[scheduleId];
    if (!existing) return;
    const updated: BotScheduleRecord = {
      ...existing,
      enabled,
      updatedAt: Date.now(),
    };
    set((state) => ({
      schedulesById: { ...state.schedulesById, [scheduleId]: updated },
    }));
    if (updated.botHostDeviceId) {
      void hostBotScheduleSetEnabled(updated.botHostDeviceId, scheduleId, enabled).catch(
        () => undefined,
      );
      mirrorWorkflowToServer(updated);
    }
  },

  deleteSchedule(scheduleId) {
    const existing = get().schedulesById[scheduleId];
    if (!existing) return;
    set((state) => {
      const next = { ...state.schedulesById };
      delete next[scheduleId];
      return { schedulesById: next };
    });
    if (existing.botHostDeviceId) {
      void hostBotScheduleDelete(existing.botHostDeviceId, scheduleId).catch(() => undefined);
    }
  },

  listSchedules(botId) {
    return Object.values(get().schedulesById)
      .filter((s) => s.botId === botId)
      .sort((a, b) => b.createdAt - a.createdAt);
  },

  async evaluateDueSchedulesOnHost(botId, botHostDeviceId) {
    const res = await hostBotScheduleEvaluate(botHostDeviceId, { bot_id: botId });
    await get().syncFromBotHost(botId, botHostDeviceId).catch(() => undefined);
    return (res.outcomes ?? []).map((o) => ({
      scheduleId: o.schedule_id,
      occurrenceId: o.occurrence_id,
      executed: o.executed,
    }));
  },

  async triggerScheduleOccurrence(scheduleId, dueIso, executor) {
    const schedule = get().schedulesById[scheduleId];
    const occurrenceId = buildScheduleOccurrenceId(scheduleId, dueIso);
    if (!schedule) {
      return { executed: false, occurrenceId, skippedReason: "not_found" };
    }
    if (!schedule.enabled) {
      return { executed: false, occurrenceId, skippedReason: "disabled" };
    }
    if (schedule.completedOccurrenceIds.includes(occurrenceId)) {
      return { executed: false, occurrenceId, skippedReason: "already_completed" };
    }

    let attempts = 0;
    const maxAttempts = Math.max(1, schedule.retryLimit + 1);
    let lastErr: string | undefined;

    while (attempts < maxAttempts) {
      // Re-check enabled before each attempt so disabling immediately halts retries too.
      const latestSchedule = get().schedulesById[scheduleId];
      if (!latestSchedule || !latestSchedule.enabled) {
        return { executed: false, occurrenceId, skippedReason: "disabled" };
      }
      attempts += 1;
      try {
        await executor(latestSchedule, occurrenceId, dueIso);
        set((state) => {
          const cur = state.schedulesById[scheduleId];
          if (!cur) return state;
          const completed = cur.completedOccurrenceIds.includes(occurrenceId)
            ? cur.completedOccurrenceIds
            : [...cur.completedOccurrenceIds, occurrenceId];
          const updated: BotScheduleRecord = {
            ...cur,
            completedOccurrenceIds: completed,
            lastRunAt: Date.now(),
            lastOccurrenceId: occurrenceId,
            lastOutcome: "completed",
            lastError: undefined,
            updatedAt: Date.now(),
          };
          const next = { ...state.schedulesById, [scheduleId]: updated };
          persistStore({ ...state, schedulesById: next });
          return { schedulesById: next };
        });
        return { executed: true, occurrenceId };
      } catch (cause) {
        lastErr = cause instanceof Error ? cause.message : String(cause);
      }
    }

    set((state) => {
      const cur = state.schedulesById[scheduleId];
      if (!cur) return state;
      const updated: BotScheduleRecord = {
        ...cur,
        lastRunAt: Date.now(),
        lastOccurrenceId: occurrenceId,
        lastOutcome: "failed",
        lastError: lastErr,
        updatedAt: Date.now(),
      };
      const next = { ...state.schedulesById, [scheduleId]: updated };
      persistStore({ ...state, schedulesById: next });
      return { schedulesById: next };
    });
    return { executed: false, occurrenceId, skippedReason: "failed" };
  },

  async evaluateDueSchedules(botId, fromMs, nowMs, executor) {
    const schedules = get().listSchedules(botId);
    const results: Array<{ scheduleId: string; occurrenceId: string; executed: boolean }> = [];
    for (const schedule of schedules) {
      if (!schedule.enabled) continue;
      const dueIsos = computeDueOccurrences(schedule, fromMs, nowMs);
      for (const dueIso of dueIsos) {
        const res = await get().triggerScheduleOccurrence(schedule.id, dueIso, executor);
        results.push({
          scheduleId: schedule.id,
          occurrenceId: res.occurrenceId,
          executed: res.executed,
        });
      }
    }
    return results;
  },
}));
