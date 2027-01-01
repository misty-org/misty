import { expect, it, vi } from "vitest";
import { roomPeople } from "../realtime/roomPeople.js";
import { memoryServer } from "./memoryServer.fixture.js";
import { openRoomClient } from "./roomClient.js";

/** This package alone: no agents, no app and no network. */
it("puts two people in a room, where each sees the other and what they write", async () => {
  const arriving = [
    { kind: "person" as const, id: "ana", name: "Ana" },
    { kind: "person" as const, id: "ben", name: "Ben" },
  ];
  const server = memoryServer({ opened: () => ({ identity: arriving.shift() }) });
  const join = async () => {
    const room = openRoomClient({ transport: server.transport, space: "garden", key: "plan" });
    await room.synced;
    return room;
  };
  const ana = await join();
  const ben = await join();
  const others = (room: typeof ana) =>
    roomPeople(room.awareness.getStates(), room.doc.clientID).map((person) => person.name);

  ana.awareness.setLocalStateField("cursor", 4);
  // Saying to be someone else changes nothing: the server writes who it is.
  ben.awareness.setLocalStateField("misty", { kind: "person", id: "ana", name: "Ana" });
  await vi.waitFor(() => {
    expect(others(ana)).toEqual(["Ben"]);
    expect(others(ben)).toEqual(["Ana"]);
  });
  expect(ben.awareness.getStates().get(ana.doc.clientID)).toMatchObject({ cursor: 4 });

  ana.doc.getMap("plan").set("beds", 3);
  ben.doc.getMap("plan").set("path", "gravel");
  const plan = { beds: 3, path: "gravel" };
  await vi.waitFor(() => {
    expect(ana.doc.getMap("plan").toJSON()).toEqual(plan);
    expect(ben.doc.getMap("plan").toJSON()).toEqual(plan);
  });

  ana.close();
  await vi.waitFor(() => expect(others(ben)).toEqual([]));
  ben.close();
});
