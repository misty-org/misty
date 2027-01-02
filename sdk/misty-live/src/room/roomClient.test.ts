import { afterEach, describe, expect, it, vi } from "vitest";
import type { MistyError } from "./errors.js";
import { memoryServer } from "./memoryServer.fixture.js";
import { openRoomClient } from "./roomClient.js";
import { CLOSE_CODES } from "./transport.js";

const settle = () => new Promise((resolve) => setTimeout(resolve, 10));

afterEach(() => {
  vi.useRealTimers();
});

describe("the room client", () => {
  it("syncs two clients through the server and shares their presence", async () => {
    const server = memoryServer();
    const one = openRoomClient({ transport: server.transport, space: "sp_1", key: "board" });
    const two = openRoomClient({ transport: server.transport, space: "sp_1", key: "board" });
    await Promise.all([one.synced, two.synced]);
    one.doc.getText("title").insert(0, "Launch");
    await vi.waitFor(() => expect(two.doc.getText("title").toString()).toBe("Launch"));
    one.awareness.setLocalStateField("cursor", 3);
    await vi.waitFor(() =>
      expect(two.awareness.getStates().get(one.doc.clientID)).toEqual({ cursor: 3 }),
    );
    expect(server.opens[0]!.request).toMatchObject({ space: "sp_1", key: "board", options: {} });
    one.close();
    await vi.waitFor(() => expect(two.awareness.getStates().has(one.doc.clientID)).toBe(false));
    two.close();
  });

  it("sends its own changes made while the link was down once it is back", async () => {
    const server = memoryServer();
    const client = openRoomClient({ transport: server.transport, space: "sp_1", key: "notes" });
    await client.synced;
    const changes: boolean[] = [];
    client.onConnection((connected) => changes.push(connected));
    server.opens[0]!.close(CLOSE_CODES.internal);
    await vi.waitFor(() => expect(client.connected).toBe(false));
    client.doc.getText("t").insert(0, "offline");
    await vi.waitFor(() => expect(server.opens).toHaveLength(2), { timeout: 3_000 });
    await vi.waitFor(() =>
      expect(server.rooms.get("notes")!.doc.getText("t").toString()).toBe("offline"),
    );
    expect(changes).toEqual([false, true]);
    client.close();
  });

  it("gives up on a final close code and says why", async () => {
    const server = memoryServer({ admit: () => CLOSE_CODES.forbidden });
    const client = openRoomClient({ transport: server.transport, space: "sp_1", key: "secret" });
    const lost = await new Promise<MistyError>((resolve) => client.onLost(resolve));
    expect(lost.code).toBe("permission_denied");
    await expect(client.synced).rejects.toMatchObject({ code: "permission_denied" });
    await settle();
    expect(server.opens).toHaveLength(1);
    client.close();
  });

  it("gives up when the server refuses how the room was opened", async () => {
    const server = memoryServer({ admit: () => CLOSE_CODES.bad_open });
    const client = openRoomClient({ transport: server.transport, space: "sp_1", key: "board" });
    const lost = await new Promise<MistyError>((resolve) => client.onLost(resolve));
    expect(lost.code).toBe("invalid");
    await settle();
    expect(server.opens).toHaveLength(1);
    client.close();
  });

  it("reconnects at once to the address a moved message names", async () => {
    let first = true;
    const server = memoryServer({
      admit: (peer) => {
        if (!first) return;
        first = false;
        peer.open({
          room: "rm_1",
          role: "edit",
          options: {},
          seats: 40,
          max_bytes: 1,
          identity: { kind: "person", id: "ana", name: "Ana" },
        });
        peer.sendText({ type: "moved", url: "wss://owner.example.com" });
        peer.close(CLOSE_CODES.moved);
        return CLOSE_CODES.moved;
      },
    });
    const client = openRoomClient({ transport: server.transport, space: "sp_1", key: "deck" });
    await client.synced;
    expect(server.opens[1]!.request.url).toBe("wss://owner.example.com");
    client.close();
  });

  it("asks for a fresh sign-in and reconnects at once after a reauth close", async () => {
    let count = 0;
    const server = memoryServer({ admit: () => (count++ === 0 ? CLOSE_CODES.reauth : undefined) });
    const client = openRoomClient({ transport: server.transport, space: "sp_1", key: "deck" });
    await client.synced;
    expect(server.opens[0]!.request.fresh).toBeUndefined();
    expect(server.opens[1]!.request.fresh).toBe(true);
    client.close();
  });

  it("reads who else is there from what the server wrote", async () => {
    const arriving = ["Ana", "Ben"];
    const server = memoryServer({
      opened: () => {
        const name = arriving.shift()!;
        return { identity: { kind: "person", id: name.toLowerCase(), name } };
      },
    });
    const ana = openRoomClient({ transport: server.transport, space: "sp_1", key: "deck" });
    const ben = openRoomClient({ transport: server.transport, space: "sp_1", key: "deck" });
    await Promise.all([ana.synced, ben.synced]);
    ana.awareness.setLocalStateField("cursor", 1);
    await vi.waitFor(() =>
      expect(ben.identity(ana.doc.clientID)).toEqual({ user_id: "ana", name: "Ana", tone: null }),
    );
    ana.close();
    ben.close();
  });
});
