import { describe, expect, it } from "vitest";
import { openOtRoom } from "./ot_room.js";
import type { OpenRequest, Transport, TransportConnection, TransportEvents } from "./transport.js";

interface TextOp {
  pos: number;
  text: string;
}

function transformInsert(incoming: TextOp, against: TextOp): TextOp {
  if (against.pos <= incoming.pos) {
    return { pos: incoming.pos + against.text.length, text: incoming.text };
  }
  return incoming;
}

function applyInsert(doc: string, op: TextOp): string {
  return doc.slice(0, op.pos) + op.text + doc.slice(op.pos);
}

function createFakeOpLogHub(options: { autoAck?: boolean } = {}): {
  transport: Transport;
  dropAll: (code?: number, reason?: string) => void;
} {
  let seq = 0;
  let connCounter = 0;
  const autoAck = options.autoAck ?? true;
  const ops: Array<{ seq: number; conn: string; payload: unknown }> = [];
  const peers = new Map<string, TransportEvents>();

  const transport: Transport = {
    open(_request: OpenRequest, events: TransportEvents): TransportConnection {
      const id = `c_${++connCounter}`;
      peers.set(id, events);
      queueMicrotask(() => {
        if (!peers.has(id)) return;
        events.opened({
          room: "rm_1",
          role: "edit",
          options: { file: "art_1", mode: "oplog" },
          seats: 32,
          maxBytes: 12 * 1024 * 1024,
          identity: { user_id: id, name: id, tone: null },
          conn: id,
        });
        if (ops.length) events.text({ type: "oplog_ops", ops });
        events.text({ type: "oplog_synced", seq });
        events.text({ type: "oplog_writer", writer: connCounter === 1, has_writer: true });
      });
      return {
        sendText(msg: Record<string, unknown>) {
          if (!autoAck) return;
          queueMicrotask(() => {
            if (!peers.has(id)) return;
            if (msg.type === "oplog_append" && msg.payload) {
              const nextSeq = ++seq;
              ops.push({ seq: nextSeq, conn: id, payload: msg.payload });
              events.text({ type: "oplog_ack", ref: msg.ref, seq: nextSeq });
              for (const [peerId, peer] of peers) {
                if (peerId !== id) {
                  peer.text({ type: "oplog_op", seq: nextSeq, conn: id, payload: msg.payload });
                }
              }
            }
          });
        },
        sendBinary(data: Uint8Array) {
          for (const [peerId, peer] of peers) {
            if (peerId !== id) peer.binary(data);
          }
        },
        close() {
          peers.delete(id);
        },
      };
    },
  };

  return {
    transport,
    dropAll(code = 1006, reason = "network lost") {
      const active = [...peers.entries()];
      peers.clear();
      for (const [, events] of active) {
        events.closed(code, reason);
      }
    },
  };
}

describe("openOtRoom", () => {
  it("converges two peers applying concurrent insertions via deterministic rebase", async () => {
    const { transport } = createFakeOpLogHub();
    let docA = "hello";
    let docB = "hello";

    const roomA = openOtRoom<TextOp>({
      transport,
      space: "sp_1",
      fileId: "art_1",
      participant: "human",
      transform: transformInsert,
      onRemoteOp: (op) => {
        docA = applyInsert(docA, op);
      },
    });
    const roomB = openOtRoom<TextOp>({
      transport,
      space: "sp_1",
      fileId: "art_1",
      participant: "agent_claude",
      agent: { id: "ag_claude", name: "Claude" },
      transform: transformInsert,
      onRemoteOp: (op) => {
        docB = applyInsert(docB, op);
      },
    });

    await Promise.all([roomA.synced, roomB.synced]);

    const opA: TextOp = { pos: 0, text: "[A]" };
    const opB: TextOp = { pos: 5, text: "[B]" };
    docA = applyInsert(docA, opA);
    docB = applyInsert(docB, opB);

    const [seqA, seqB] = await Promise.all([roomA.sendOp(opA), roomB.sendOp(opB)]);
    expect(seqA).toBe(1);
    expect(seqB).toBe(2);
    expect(docA).toBe("[A]hello[B]");
    expect(docB).toBe("[A]hello[B]");

    roomA.close();
    roomB.close();
  });

  it("rejects inflight, queued, and subsequent sendOp calls immediately on close()", async () => {
    const { transport } = createFakeOpLogHub({ autoAck: false });
    const room = openOtRoom<TextOp>({
      transport,
      space: "sp_1",
      fileId: "art_1",
      participant: "agent",
      transform: transformInsert,
    });
    await room.synced;

    const first = room.sendOp({ pos: 0, text: "inflight" });
    const second = room.sendOp({ pos: 1, text: "queued" });

    room.close();

    await expect(first).rejects.toMatchObject({ code: "closed" });
    await expect(second).rejects.toMatchObject({ code: "closed" });
    await expect(room.sendOp({ pos: 2, text: "after" })).rejects.toMatchObject({ code: "closed" });
  });

  it("rejects sendOp immediately after the transport disconnects instead of hanging", async () => {
    const { transport, dropAll } = createFakeOpLogHub({ autoAck: false });
    const room = openOtRoom<TextOp>({
      transport,
      space: "sp_1",
      fileId: "art_1",
      participant: "agent",
      transform: transformInsert,
    });
    await room.synced;

    const pending = room.sendOp({ pos: 0, text: "before-drop" });
    dropAll(1006, "socket dropped");

    await expect(pending).rejects.toMatchObject({ code: "closed", message: "socket dropped" });
    await expect(room.sendOp({ pos: 1, text: "after-drop" })).rejects.toMatchObject({
      code: "closed",
      message: "socket dropped",
    });
  });

  it("rejects synced promise when closed before initial sync completes", async () => {
    const { transport } = createFakeOpLogHub({ autoAck: false });
    const room = openOtRoom<TextOp>({
      transport,
      space: "sp_1",
      fileId: "art_1",
      participant: "agent",
      transform: transformInsert,
    });
    const syncedPromise = room.synced;
    room.close();
    await expect(syncedPromise).rejects.toMatchObject({ code: "closed" });
  });
});
