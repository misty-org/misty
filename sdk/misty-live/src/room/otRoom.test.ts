import { describe, expect, it } from "vitest";
import { openOtRoom } from "./otRoom.js";
import type { OpenRequest, Transport, TransportConnection, TransportEvents } from "./transport.js";

interface TextOp {
  pos: number;
  text: string;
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
          max_bytes: 12 * 1024 * 1024,
          identity: { kind: "person", id, name: id },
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
  it("sends each change to everyone else in the room", async () => {
    const { transport } = createFakeOpLogHub();
    const join = async (participant: string) => {
      const got: TextOp[] = [];
      const room = openOtRoom<TextOp>({
        transport,
        space: "sp_1",
        fileId: "art_1",
        participant,
        onRemoteOp: (op) => got.push(op),
      });
      await room.synced;
      return { got, room };
    };
    const one = await join("human");
    const two = await join("agent_claude");
    const first = { pos: 0, text: "[A]" };
    const second = { pos: 5, text: "[B]" };
    expect(await Promise.all([one.room.sendOp(first), two.room.sendOp(second)])).toEqual([1, 2]);
    expect(one.got).toEqual([second]);
    expect(two.got).toEqual([first]);
    one.room.close();
    two.room.close();
  });

  it("rejects inflight, queued, and subsequent sendOp calls immediately on close()", async () => {
    const { transport } = createFakeOpLogHub({ autoAck: false });
    const room = openOtRoom<TextOp>({
      transport,
      space: "sp_1",
      fileId: "art_1",
      participant: "agent",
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
    });
    const syncedPromise = room.synced;
    room.close();
    await expect(syncedPromise).rejects.toMatchObject({ code: "closed" });
  });
});
