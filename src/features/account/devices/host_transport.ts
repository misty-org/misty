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
