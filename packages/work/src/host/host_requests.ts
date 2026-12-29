import type { HostStreamHandlers } from "./host_connection";
import type {
  HostEnvironmentSummary,
  HostProviderStatus,
  ApprovalDecisionValue,
  HostBotRunSetup,
  HostBotStateResponse,
  HostDurableBotDelegation,
  HostDurableBotSchedule,
  HostScheduledRun,
  RequestAnswer,
  HostChangesResult,
  HostFolderListResult,
  HostFolderReadResult,
  HostStatusResult,
  HostStreamEvent,
  HostStreamHandle,
  HostSubscribeInitial,
  HostTerminalInfo,
  TerminalStreamEvent,
} from "./host_types";

/** Reaches a computer that is signed in to the same account. */
export interface HostTransport {
  request<T = unknown>(hostId: string, op: string, args?: Record<string, unknown>): Promise<T>;
  stream<TInitial = unknown, TEvent = unknown>(
    hostId: string,
    op: string,
    args: Record<string, unknown>,
    handlers: HostStreamHandlers<TEvent>,
  ): Promise<HostStreamHandle<TInitial>>;
}

let current: (() => HostTransport) | null = null;

/** Each app says once how it reaches the owner's computers. */
export function setHostTransport(transport: () => HostTransport): void {
  current = transport;
}

export function hostTransport(): HostTransport {
  if (!current) throw new Error("This app hasn't said how it reaches computers.");
  return current();
}

export function hostStatus(hostId: string): Promise<HostStatusResult> {
  return hostTransport().request<HostStatusResult>(hostId, "status.get", {});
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
    | { session?: string; run_id?: string; request_id: string; answer: RemoteTurnAnswerInput },
) {
  return hostTransport().request<{ ok: boolean }>(
    hostId,
    "approval.answer",
    "answer" in params ? { ...params, answer: normalizeRequestAnswer(params.answer) } : params,
  );
}

export interface HostEnvironmentApplyResponse {
  accepted: boolean;
  summary: HostEnvironmentSummary;
  pendingLocalApprovals: string[];
  blockedReasons: string[];
}

export function hostProvidersProbe(
  hostId: string,
  refresh = false,
): Promise<{ providers: HostProviderStatus[] }> {
  return hostTransport().request(hostId, "providers.probe", { refresh });
}

export function hostEnvironmentGet(hostId: string): Promise<HostEnvironmentSummary> {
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
  /** The Bot this turn is for. Its session is one of the Bot's conversations. */
  bot_id?: string;
  run_id: string;
  request_id?: string;
  provider: string;
  prompt: string;
  model?: string;
  location?: string;
  instructions?: string;
  approval_policy?: string;
  effort?: string;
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
    ...(params.bot_id ? { bot_id: params.bot_id } : {}),
    run_id: params.run_id,
    request_id: requestId,
    provider: params.provider,
    prompt: params.prompt,
    ...(params.model !== undefined ? { model: params.model } : {}),
    ...(params.effort !== undefined ? { effort: params.effort } : {}),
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

/** Tells a running agent something more. Sending again with the same ID never says it twice. */
export function hostSteerTurn(
  hostId: string,
  params: { run_id: string; text: string; client_message_id: string },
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
    setup?: HostBotRunSetup;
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

export function hostBotScheduleRun(
  hostId: string,
  scheduleId: string,
): Promise<{ run: HostScheduledRun }> {
  return hostTransport().request<{ run: HostScheduledRun }>(hostId, "bot.schedule.run", {
    schedule_id: scheduleId,
  });
}

/** Says where a Bot works on its own computer, which is the only place that keeps it. */
export function hostBotFolderSet(
  hostId: string,
  session: string,
  folder: string | null,
): Promise<{ folder: string | null }> {
  return hostTransport().request<{ folder: string | null }>(hostId, "bot.folder.set", {
    session,
    folder,
  });
}
