import * as decoding from "lib0/decoding";
import * as encoding from "lib0/encoding";
import {
  Awareness,
  applyAwarenessUpdate,
  encodeAwarenessUpdate,
  removeAwarenessStates,
} from "y-protocols/awareness";
import * as Y from "yjs";
import { MistyError } from "./errors.js";
import { identityOf, stopOutdatedCheck } from "./roomClient.js";
import type { Transport, TransportConnection } from "./transport.js";
import type { Identity } from "./types.js";

const MSG_AWARENESS = 1;
const MSG_AWARENESS_QUERY = 3;

interface OtEnvelope<TOp> {
  baseRev: number;
  participant: string;
  op: TOp;
}

interface OtRoomOptions<TOp> {
  transport: Transport;
  space: string;
  fileId: string;
  participant: string;
  onRemoteOp?: (op: TOp) => void;
}

export interface OtPeer {
  clientId: number;
  identity: Identity | null;
  presence: Record<string, unknown> | null;
}

export interface OtRoomClient<TOp> {
  readonly awareness: Awareness;
  readonly synced: Promise<void>;
  sendOp(op: TOp): Promise<number>;
  setPresence(presence: Record<string, unknown> | null): void;
  peers(): OtPeer[];
  close(): void;
}

interface PendingOp<TOp> {
  ref: string;
  op: TOp;
  resolve: (seq: number) => void;
  reject: (error: Error) => void;
}

function encodeAwarenessFrame(update: Uint8Array): Uint8Array {
  const enc = encoding.createEncoder();
  encoding.writeVarUint(enc, MSG_AWARENESS);
  encoding.writeVarUint8Array(enc, update);
  return encoding.toUint8Array(enc);
}

function encodeAwarenessQuery(): Uint8Array {
  const enc = encoding.createEncoder();
  encoding.writeVarUint(enc, MSG_AWARENESS_QUERY);
  return encoding.toUint8Array(enc);
}

export function openOtRoom<TOp>(options: OtRoomOptions<TOp>): OtRoomClient<TOp> {
  const doc = new Y.Doc();
  const awareness = new Awareness(doc);
  stopOutdatedCheck(awareness);

  let closed = false;
  let disconnectError: MistyError | null = null;
  let serverRev = 0;
  let editable = true;
  let conn: TransportConnection | null = null;
  let inflight: PendingOp<TOp> | null = null;
  const pending: PendingOp<TOp>[] = [];
  let refCounter = 0;

  let resolveSynced!: () => void;
  let rejectSynced!: (err: Error) => void;
  let hasSynced = false;
  let syncedSettled = false;
  const synced = new Promise<void>((resolve, reject) => {
    resolveSynced = resolve;
    rejectSynced = reject;
  });

  const rejectAllPending = (err: MistyError) => {
    if (!syncedSettled) {
      syncedSettled = true;
      rejectSynced(err);
    }
    if (inflight) {
      const active = inflight;
      inflight = null;
      active.reject(err);
    }
    while (pending.length > 0) {
      pending.shift()!.reject(err);
    }
  };

  const flush = () => {
    if (closed || !conn || !hasSynced || inflight || pending.length === 0) return;
    inflight = pending.shift()!;
    const envelope: OtEnvelope<TOp> = {
      baseRev: serverRev,
      participant: options.participant,
      op: inflight.op,
    };
    conn.sendText({
      type: "oplog_append",
      ref: inflight.ref,
      payload: envelope,
    });
  };

  const applyRemote = (seq: number, envelope: OtEnvelope<TOp>) => {
    serverRev = Math.max(serverRev, seq);
    options.onRemoteOp?.(envelope.op);
  };

  const onAwarenessUpdate = (
    { added, updated, removed }: { added: number[]; updated: number[]; removed: number[] },
    origin: unknown,
  ) => {
    if (origin === "remote" || !conn || closed) return;
    const changed = [...added, ...updated, ...removed];
    if (!changed.length) return;
    conn.sendBinary(encodeAwarenessFrame(encodeAwarenessUpdate(awareness, changed)));
  };
  awareness.on("update", onAwarenessUpdate);

  const handleText = (msg: Record<string, unknown>) => {
    switch (msg.type) {
      case "oplog_ops":
        if (Array.isArray(msg.ops)) {
          for (const entry of msg.ops as Array<{ seq: number; payload: OtEnvelope<TOp> }>) {
            if (entry.seq > serverRev && entry.payload) applyRemote(entry.seq, entry.payload);
          }
        }
        break;
      case "oplog_synced":
        if (typeof msg.seq === "number") serverRev = Math.max(serverRev, msg.seq);
        if (!hasSynced) {
          hasSynced = true;
          if (!syncedSettled) {
            syncedSettled = true;
            resolveSynced();
          }
        }
        flush();
        break;
      case "oplog_op":
        if (typeof msg.seq === "number" && msg.payload) {
          applyRemote(msg.seq, msg.payload as OtEnvelope<TOp>);
        }
        break;
      case "oplog_ack":
        if (inflight && typeof msg.seq === "number") {
          const acked = inflight;
          inflight = null;
          serverRev = Math.max(serverRev, msg.seq);
          acked.resolve(msg.seq);
          flush();
        }
        break;
      case "error":
        if (inflight) {
          const failed = inflight;
          inflight = null;
          failed.reject(new MistyError("read_only", String(msg.message ?? "Operation rejected")));
        }
        break;
    }
  };

  const handleBinary = (data: Uint8Array) => {
    const dec = decoding.createDecoder(data);
    const kind = decoding.readVarUint(dec);
    if (kind === MSG_AWARENESS) {
      applyAwarenessUpdate(awareness, decoding.readVarUint8Array(dec), "remote");
    }
  };

  conn = options.transport.open(
    {
      space: options.space,
      key: `file:${options.fileId}`,
      options: { file: options.fileId, mode: "oplog" },
    },
    {
      opened: (info) => {
        editable = info.role !== "view";
        conn?.sendBinary(encodeAwarenessQuery());
      },
      text: handleText,
      binary: handleBinary,
      closed: (code, reason) => {
        conn = null;
        closed = true;
        const err = new MistyError("closed", reason || `Room closed (${code})`);
        disconnectError = err;
        rejectAllPending(err);
      },
    },
  );

  return {
    awareness,
    synced,
    sendOp(op) {
      if (closed || !conn) {
        return Promise.reject(
          disconnectError ?? new MistyError("closed", "The live room is closed or disconnected."),
        );
      }
      if (!editable) return Promise.reject(new MistyError("read_only", "This room is read-only."));
      return new Promise<number>((resolve, reject) => {
        pending.push({ ref: `op_${++refCounter}`, op, resolve, reject });
        flush();
      });
    },
    setPresence(presence) {
      if (closed) return;
      if (presence === null) {
        awareness.setLocalState(null);
        return;
      }
      awareness.setLocalState({
        presence,
      });
    },
    peers() {
      const out: OtPeer[] = [];
      for (const [clientId, state] of awareness.getStates()) {
        if (clientId === doc.clientID || !state) continue;
        const record = state as Record<string, unknown>;
        out.push({
          clientId,
          identity: identityOf(record),
          presence: (record.presence as Record<string, unknown> | null) ?? null,
        });
      }
      return out;
    },
    close() {
      if (closed) return;
      closed = true;
      const err = new MistyError("closed", "The room was closed.");
      disconnectError = err;
      rejectAllPending(err);
      removeAwarenessStates(awareness, [doc.clientID], "destroy");
      awareness.off("update", onAwarenessUpdate);
      awareness.destroy();
      doc.destroy();
      const active = conn;
      conn = null;
      active?.close();
    },
  };
}
