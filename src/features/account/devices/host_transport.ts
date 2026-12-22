import { createPort } from "@/shared/lib/seams";
import {
  openHostStream,
  sendHostRequest,
  type HostChangesResult,
  type HostFolderListResult,
  type HostFolderReadResult,
  type HostRunsResult,
  type HostStatusResult,
  type HostStreamEvent,
  type HostStreamHandle,
  type HostSubscribeInitial,
  type HostTerminalInfo,
  type TerminalStreamEvent,
} from "./remote_control";

export interface HostTransport {
  request<T = unknown>(hostId: string, op: string, args?: Record<string, unknown>): Promise<T>;
  stream<TInitial = unknown, TEvent = unknown>(
    hostId: string,
    op: string,
    args: Record<string, unknown>,
    handlers: {
      onData: (event: TEvent) => void;
      onClose?: (reason: string) => void;
    },
  ): Promise<HostStreamHandle<TInitial>>;
}

export const relayHostTransport: HostTransport = {
  request: (hostId, op, args = {}) => sendHostRequest(hostId, op, args),
  stream: (hostId, op, args, handlers) => openHostStream(hostId, op, args, handlers),
};

export const hostTransportPort = createPort<HostTransport>("host-transport");

export function hostTransport(): HostTransport {
  return hostTransportPort.maybe() ?? relayHostTransport;
}

export function hostStatus(hostId: string): Promise<HostStatusResult> {
  return hostTransport().request<HostStatusResult>(hostId, "status.get", {});
}

export function hostRuns(hostId: string): Promise<HostRunsResult> {
  return hostTransport().request<HostRunsResult>(hostId, "runs.list", {});
}

export function hostSubscribe(
  hostId: string,
  handlers: {
    onData: (event: HostStreamEvent) => void;
    onClose?: (reason: string) => void;
  },
): Promise<HostStreamHandle<HostSubscribeInitial>> {
  return hostTransport().stream<HostSubscribeInitial, HostStreamEvent>(
    hostId,
    "host.subscribe",
    {},
    handlers,
  );
}

export function hostOpenTerminal(
  hostId: string,
  options: { folder?: string; cols?: number; rows?: number } = {},
): Promise<HostTerminalInfo> {
  return hostTransport().request<HostTerminalInfo>(hostId, "terminal.open", options);
}

export function hostAttachTerminal(
  hostId: string,
  terminalId: string,
  handlers: {
    onData: (event: TerminalStreamEvent) => void;
    onClose?: (reason: string) => void;
  },
  options?: number | { sinceSeq?: number; snapshotChunks: true },
): Promise<HostStreamHandle<HostTerminalInfo>> {
  const sinceSeq = typeof options === "number" ? options : options?.sinceSeq;
  return hostTransport().stream<HostTerminalInfo, TerminalStreamEvent>(
    hostId,
    "terminal.attach",
    {
      id: terminalId,
      ...(sinceSeq !== undefined && { since_seq: sinceSeq }),
      ...(typeof options === "object" && options?.snapshotChunks && { snapshot_chunks: true }),
    },
    handlers,
  );
}

export function hostTerminalInput(hostId: string, terminalId: string, data: string) {
  // Host proofs cover the exact serialized arguments. Use serde_json's
  // default key order for hosts built without preserve_order.
  return hostTransport().request<{ written: number }>(hostId, "terminal.input", {
    data,
    id: terminalId,
  });
}

export function hostTerminalResize(hostId: string, terminalId: string, cols: number, rows: number) {
  return hostTransport().request<{ ok: boolean }>(hostId, "terminal.resize", {
    cols,
    id: terminalId,
    rows,
  });
}

export function hostTerminalClose(hostId: string, terminalId: string) {
  return hostTransport().request<{ ok: boolean }>(hostId, "terminal.close", { id: terminalId });
}

export function hostAnswerApproval(
  hostId: string,
  params:
    | { session?: string; run_id?: string; ask: number; verdict: string }
    | { session?: string; run_id?: string; request_id: string; answer: unknown },
) {
  return hostTransport().request<{ ok: boolean }>(hostId, "approval.answer", params);
}

export interface HostEnvironmentApplyResponse {
  accepted: boolean;
  summary: import("@/features/environment").HostEnvironmentSummary;
  pendingLocalApprovals: string[];
  blockedReasons: string[];
}

export function hostProvidersProbe(
  hostId: string,
  refresh = false,
): Promise<{ providers: import("@/features/environment").HostProviderStatus[] }> {
  return hostTransport().request(hostId, "providers.probe", { refresh });
}

export function hostEnvironmentGet(
  hostId: string,
): Promise<import("@/features/environment").HostEnvironmentSummary> {
  return hostTransport().request(hostId, "environment.get", {});
}

export function hostEnvironmentApply(
  hostId: string,
  toml: string,
): Promise<HostEnvironmentApplyResponse> {
  return hostTransport().request(hostId, "environment.apply", { toml });
}

export interface HostRemoteTurnStartParams {
  session: string;
  run_id: string;
  request_id?: string;
  provider: string;
  prompt: string;
  model?: string;
  location?: string;
  instructions?: string;
  approval_policy?: string;
  client_message_id?: string;
}

export interface HostRemoteTurnAck {
  accepted: boolean;
  session: string;
  run_id: string;
  request_id?: string;
  outcome?: string;
  message?: string;
  raw?: string;
}

export type ApprovalDecisionValue =
  | "allow_once"
  | "allow_thread"
  | "allow_always"
  | "deny"
  | "deny_with_note"
  | "cancel";

export type RequestAnswer =
  | {
      kind: "approval";
      answer: {
        decision: ApprovalDecisionValue;
        note?: string;
      };
    }
  | { kind: "input"; answer: unknown }
  | { kind: "plan"; answer: unknown };

export type LegacyRequestAnswer = {
  kind: "allow" | "deny";
  note?: string;
};

export type RemoteTurnAnswerInput = RequestAnswer | LegacyRequestAnswer;

export function generateTurnRequestId(): string {
  const bytes = new Uint8Array(16);
  crypto.getRandomValues(bytes);
  let out = "req_";
  for (const byte of bytes) out += byte.toString(16).padStart(2, "0");
  return out;
}

export function normalizeRequestAnswer(input: RemoteTurnAnswerInput): RequestAnswer {
  if (input.kind === "allow") {
    return { kind: "approval", answer: { decision: "allow_once" } };
  }
  if (input.kind === "deny") {
    const note = typeof input.note === "string" && input.note.trim() ? input.note : undefined;
    return {
      kind: "approval",
      answer: note ? { decision: "deny_with_note", note } : { decision: "deny" },
    };
  }
  return input as RequestAnswer;
}

export async function hostRemoteTurnStart(
  hostId: string,
  params: HostRemoteTurnStartParams,
): Promise<HostRemoteTurnAck> {
  const requestId =
    params.request_id?.trim() || params.client_message_id?.trim() || generateTurnRequestId();
  const payload: Record<string, unknown> = {
    session: params.session,
    run_id: params.run_id,
    request_id: requestId,
    provider: params.provider,
    prompt: params.prompt,
    ...(params.model !== undefined ? { model: params.model } : {}),
    ...(params.location !== undefined ? { location: params.location } : {}),
    ...(params.instructions !== undefined ? { instructions: params.instructions } : {}),
    ...(params.approval_policy !== undefined ? { approval_policy: params.approval_policy } : {}),
    client_message_id: params.client_message_id?.trim() || requestId,
  };
  const res = await hostTransport().request<
    Partial<HostRemoteTurnAck> & { ok?: boolean; outcome?: unknown; raw?: string }
  >(hostId, "remote.turn.start", payload);
  const outcome =
    res.outcome === undefined
      ? undefined
      : typeof res.outcome === "string"
        ? res.outcome
        : JSON.stringify(res.outcome);
  return {
    accepted: res.accepted ?? Boolean(res.ok),
    session: res.session ?? params.session,
    run_id: res.run_id ?? params.run_id,
    request_id: res.request_id ?? requestId,
    ...(outcome !== undefined ? { outcome } : {}),
    ...(res.message !== undefined ? { message: res.message } : {}),
    ...(res.raw !== undefined ? { raw: res.raw } : {}),
  };
}

export function hostRemoteTurnAnswer(
  hostId: string,
  params: { session: string; request_id: string; answer: RemoteTurnAnswerInput },
) {
  return hostTransport().request<{ ok?: boolean; session?: string; request_id?: string }>(
    hostId,
    "remote.turn.answer",
    {
      session: params.session,
      request_id: params.request_id,
      answer: normalizeRequestAnswer(params.answer),
    },
  );
}

export function hostSteerTurn(
  hostId: string,
  params: { session?: string; run_id?: string; text: string },
) {
  return hostTransport().request<unknown>(hostId, "turn.steer", params);
}

export function hostStopTurn(
  hostId: string,
  params: { session?: string; run_id?: string; force?: boolean },
) {
  return hostTransport().request<unknown>(hostId, "turn.stop", params);
}

export function hostListFolder(hostId: string, path: string): Promise<HostFolderListResult> {
  return hostTransport().request<HostFolderListResult>(hostId, "folder.list", { path });
}

export function hostReadFile(hostId: string, path: string): Promise<HostFolderReadResult> {
  return hostTransport().request<HostFolderReadResult>(hostId, "folder.read", { path });
}

export function hostGetChanges(hostId: string, path: string): Promise<HostChangesResult> {
  return hostTransport().request<HostChangesResult>(hostId, "changes.get", { path });
}

// --- Authoritative durable Bot controller RPCs (executed on dedicated Bot host C) ---

export interface HostDurableDelegationApproval {
  request_id: string;
  tool: string;
  summary: string;
  status: "pending" | "decided";
  decision?: ApprovalDecisionValue;
  note?: string;
  decided_at_ms?: number;
}

export interface HostDurableBotDelegation {
  delegation_id: string;
  bot_id: string;
  parent_request_id: string;
  child_request_id: string;
  run_id: string;
  target_device_id: string;
  target_device_name: string;
  target_workspace_id: string;
  target_workspace_name: string;
  target_session_id: string;
  provider: string;
  model?: string;
  location?: string;
  prompt: string;
  status:
    | "accepted"
    | "running"
    | "needs_input"
    | "completed"
    | "failed"
    | "canceled"
    | "offline_blocked";
  output: string;
  error?: string;
  pending_approvals: HostDurableDelegationApproval[];
  needs_review?: boolean;
  created_at_ms: number;
  updated_at_ms: number;
}

export interface HostDurableBotSchedule {
  id: string;
  bot_id: string;
  name: string;
  prompt: string;
  cron: string;
  timezone: string;
  retry_limit: number;
  missed_run_policy: "skip" | "run_once" | "catch_up";
  enabled: boolean;
  target_device_id?: string;
  target_workspace_id?: string;
  effect_marker_file?: string;
  completed_occurrence_ids: string[];
  in_flight_occurrence_id?: string;
  last_run_at_ms?: number;
  last_occurrence_id?: string;
  last_outcome?: "completed" | "failed" | "skipped" | "running" | "needs_review";
  last_error?: string;
  created_at_ms: number;
  updated_at_ms: number;
}

export interface HostBotStateResponse {
  delegations: HostDurableBotDelegation[];
  schedules: HostDurableBotSchedule[];
  reconciled_after_restart: boolean;
  last_evaluated_ms: number;
}

export function hostBotStateGet(hostId: string, botId?: string): Promise<HostBotStateResponse> {
  return hostTransport().request<HostBotStateResponse>(
    hostId,
    "bot.state.get",
    botId ? { bot_id: botId } : {},
  );
}

export function hostBotDelegationDispatch(
  hostId: string,
  params: {
    delegation_id?: string;
    bot_id: string;
    parent_request_id: string;
    child_request_id: string;
    run_id?: string;
    target_device_id: string;
    target_device_name?: string;
    target_workspace_id: string;
    target_workspace_name: string;
    target_session_id: string;
    provider: string;
    model?: string;
    location?: string;
    prompt: string;
    target_online?: boolean;
    target_revoked?: boolean;
  },
): Promise<{ delegation: HostDurableBotDelegation; idempotent_replay: boolean }> {
  return hostTransport().request<{
    delegation: HostDurableBotDelegation;
    idempotent_replay: boolean;
  }>(hostId, "bot.delegation.dispatch", params);
}

export function hostBotDelegationEvent(
  hostId: string,
  params: {
    delegation_id: string;
    kind: string;
    payload?: Record<string, unknown>;
  },
): Promise<{ delegation: HostDurableBotDelegation }> {
  return hostTransport().request<{ delegation: HostDurableBotDelegation }>(
    hostId,
    "bot.delegation.event",
    params,
  );
}

export function hostBotDelegationAnswer(
  hostId: string,
  params: {
    delegation_id: string;
    request_id: string;
    decision: ApprovalDecisionValue;
    note?: string;
  },
): Promise<{ ok: boolean; delegation: HostDurableBotDelegation }> {
  return hostTransport().request<{ ok: boolean; delegation: HostDurableBotDelegation }>(
    hostId,
    "bot.delegation.answer",
    params,
  );
}

export function hostBotDelegationCancel(
  hostId: string,
  delegationId: string,
): Promise<{ ok: boolean; delegation: HostDurableBotDelegation }> {
  return hostTransport().request<{ ok: boolean; delegation: HostDurableBotDelegation }>(
    hostId,
    "bot.delegation.cancel",
    { delegation_id: delegationId },
  );
}

export function hostBotScheduleUpsert(
  hostId: string,
  params: {
    id?: string;
    bot_id: string;
    name: string;
    prompt: string;
    cron: string;
    timezone?: string;
    retry_limit?: number;
    missed_run_policy?: "skip" | "run_once" | "catch_up";
    enabled?: boolean;
    target_device_id?: string;
    target_workspace_id?: string;
    effect_marker_file?: string;
  },
): Promise<{ schedule: HostDurableBotSchedule }> {
  return hostTransport().request<{ schedule: HostDurableBotSchedule }>(
    hostId,
    "bot.schedule.upsert",
    params,
  );
}

export function hostBotScheduleSetEnabled(
  hostId: string,
  scheduleId: string,
  enabled: boolean,
): Promise<{ schedule: HostDurableBotSchedule }> {
  return hostTransport().request<{ schedule: HostDurableBotSchedule }>(
    hostId,
    "bot.schedule.set_enabled",
    { schedule_id: scheduleId, enabled },
  );
}

export function hostBotScheduleDelete(
  hostId: string,
  scheduleId: string,
): Promise<{ deleted: boolean }> {
  return hostTransport().request<{ deleted: boolean }>(hostId, "bot.schedule.delete", {
    schedule_id: scheduleId,
  });
}

export function hostBotScheduleEvaluate(
  hostId: string,
  params: { bot_id?: string; from_ms?: number; now_ms?: number } = {},
): Promise<{
  outcomes: Array<{
    schedule_id: string;
    occurrence_id: string;
    due_iso: string;
    executed: boolean;
    skipped_reason?: string;
  }>;
}> {
  return hostTransport().request(hostId, "bot.schedule.evaluate", params);
}
