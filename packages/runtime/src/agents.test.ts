import { describe, expect, it, vi } from "vitest";
import * as Y from "yjs";
import { AGENT_CLAIM, joinAsAgent, localAgentIdentity } from "./agents.js";
import { memoryServer } from "./memory_server.fixture.js";
import { openRoomClient } from "./room_client.js";

const scout = { id: "ag_1", name: "Scout" };

async function roomPair(key = "board") {
  const { transport } = memoryServer();
  const room = openRoomClient({ transport, space: "sp_1", key });
  const watcher = openRoomClient({ transport, space: "sp_1", key });
  await Promise.all([room.synced, watcher.synced]);
  const close = () => {
    room.close();
    watcher.close();
  };
  return { room, watcher, close };
}

describe("an agent in a room", () => {
  it("starts from what the room has applied, never from changes the room still waits on", async () => {
    const { room, watcher, close } = await roomPair();
    const elsewhere = new Y.Doc();
    elsewhere.getText("t").insert(0, "first");
    const first = Y.encodeStateAsUpdate(elsewhere);
    const before = Y.encodeStateVector(elsewhere);
    elsewhere.getText("t").insert(5, " second");
    const second = Y.encodeStateAsUpdate(elsewhere, before);
    Y.applyUpdate(room.doc, second);
    expect(room.doc.store.pendingStructs).not.toBeNull();
    const agent = joinAsAgent(room, scout);
    expect(agent.doc.store.pendingStructs).toBeNull();
    const sent: unknown[] = [];
    room.doc.on("update", (_update: Uint8Array, origin: unknown) => sent.push(origin));
    agent.transact((doc) => doc.getMap("cards").set("c1", "Launch"));
    expect(sent).toContain(agent.origin);
    Y.applyUpdate(room.doc, first);
    expect(room.doc.getText("t").toString()).toBe("first second");
    expect(agent.doc.getText("t").toString()).toBe("first second");
    await vi.waitFor(() => expect(watcher.doc.getMap("cards").get("c1")).toBe("Launch"));
    agent.destroy();
    elsewhere.destroy();
    close();
  });

  it("edits live for everyone under its own origin, outside the person's own changes", async () => {
    const { room, watcher, close } = await roomPair();
    const agent = joinAsAgent(room, scout);
    expect(joinAsAgent(room, scout)).toBe(agent);
    expect(agent.clientId).not.toBe(room.doc.clientID);
    const origins: unknown[] = [];
    room.doc.on("afterTransaction", (transaction: Y.Transaction) => origins.push(transaction.origin));
    agent.transact((doc) => doc.getMap("cards").set("c1", "Launch"));
    expect(room.doc.getMap("cards").get("c1")).toBe("Launch");
    expect(origins).toContain(agent.origin);
    await vi.waitFor(() => expect(watcher.doc.getMap("cards").get("c1")).toBe("Launch"));
    room.doc.getMap("cards").set("c2", "Person");
    expect(agent.doc.getMap("cards").get("c2")).toBe("Person");
    agent.destroy();
    close();
  });

  it("undoes and redoes only its own changes in the scope it names", async () => {
    const { room, close } = await roomPair();
    const agent = joinAsAgent(room, scout, { scope: (doc) => doc.getMap("cards"), captureTimeout: 0 });
    expect(agent.undoManager).not.toBeNull();
    agent.transact((doc) => doc.getMap("cards").set("c1", "Agent"));
    room.doc.getMap("cards").set("c2", "Person");
    expect(agent.undo()).toBe(true);
    expect(room.doc.getMap("cards").toJSON()).toEqual({ c2: "Person" });
    expect(agent.redo()).toBe(true);
    expect(room.doc.getMap("cards").toJSON()).toEqual({ c1: "Agent", c2: "Person" });
    expect(agent.redo()).toBe(false);
    agent.destroy();
    expect(agent.undo()).toBe(false);
    close();
  });

  it("has no undo without a scope", async () => {
    const { room, close } = await roomPair();
    const agent = joinAsAgent(room, scout);
    expect(agent.undoManager).toBeNull();
    expect(agent.undo()).toBe(false);
    expect(agent.redo()).toBe(false);
    agent.destroy();
    close();
  });

  it("publishes its presence and what its last change touched to the room's awareness", async () => {
    const { room, watcher, close } = await roomPair();
    const agent = joinAsAgent(room, scout);
    agent.setPresence({ selected: ["c1"] });
    agent.transact((doc) => {
      doc.getMap("cards").set("c1", new Y.Text());
      doc.getText("title").insert(0, "Hi");
    });
    agent.transact((doc) => (doc.getMap("cards").get("c1") as Y.Text).insert(0, "red"));
    expect(agent.editing).toContainEqual({ type: "cards", key: "c1" });
    const state = room.awareness.getStates().get(agent.clientId);
    expect(state).toMatchObject({ [AGENT_CLAIM]: "ag_1", presence: { selected: ["c1"] }, editing: expect.arrayContaining([{ type: "cards", key: "c1" }]) });
    await vi.waitFor(() => expect(watcher.awareness.getStates().get(agent.clientId)).toMatchObject({ [AGENT_CLAIM]: "ag_1" }));
    agent.transact((doc) => doc.getText("title").insert(0, "Oh "));
    expect(agent.editing).toEqual([{ type: "title", key: "" }]);
    agent.destroy();
    expect(room.awareness.getStates().has(agent.clientId)).toBe(false);
    agent.setPresence({ selected: [] });
    close();
  });

  it("caps what it says it is editing", async () => {
    const { room, close } = await roomPair();
    const agent = joinAsAgent(room, scout);
    agent.transact((doc) => {
      for (let index = 0; index < 40; index += 1) doc.getMap("cards").set(`c${index}`, index);
    });
    expect(agent.editing).toHaveLength(32);
    agent.destroy();
    close();
  });

  it("carries its person's identity under its own name, until it leaves", async () => {
    const { room, close } = await roomPair();
    const agent = joinAsAgent(room, scout);
    expect(localAgentIdentity(room, agent.clientId)).toMatchObject({ name: "Scout", agent: scout });
    agent.destroy();
    agent.destroy();
    expect(localAgentIdentity(room, agent.clientId)).toBeNull();
    expect(() => agent.transact(() => undefined)).toThrow("Scout has left this room.");
    close();
  });

  it("lets several agents work in one room side by side", async () => {
    const { room, close } = await roomPair();
    const one = joinAsAgent(room, scout);
    const two = joinAsAgent(room, { id: "ag_2", name: "Pixel" });
    one.transact((doc) => doc.getMap("cards").set("a", 1));
    two.transact((doc) => doc.getMap("cards").set("b", 2));
    expect(one.doc.getMap("cards").toJSON()).toEqual({ a: 1, b: 2 });
    one.destroy();
    two.destroy();
    close();
  });
});
