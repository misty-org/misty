import type { HostStreamHandlers } from "./host_connection";
import type {
  HostEnvironmentSummary,
  HostProviderStatus,
  RequestAnswer,
  HostChangesResult,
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

export type LegacyRequestAnswer = {
  kind: "allow" | "deny";
  note?: string;
};

export type RemoteTurnAnswerInput = RequestAnswer | LegacyRequestAnswer;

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

export function hostGetChanges(hostId: string, path: string): Promise<HostChangesResult> {
  return hostTransport().request<HostChangesResult>(hostId, "changes.get", { path });
}
