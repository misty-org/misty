import { EventEmitter } from "events";
import { RoomEvent, type Room } from "livekit-client";
import { afterEach, expect, it, vi } from "vitest";
import { CallSignals } from "@misty/work/calls/call_signals";

interface Sent {
  payload: Uint8Array;
  options: { topic?: string; destinationIdentities?: string[] };
}

class FakeRoom extends EventEmitter {
  peers: FakeRoom[] = [];
  sent: Sent[] = [];
  localParticipant: {
    identity: string;
    publishData(payload: Uint8Array, options: Sent["options"]): Promise<void>;
  };

  constructor(identity: string) {
    super();
    this.localParticipant = {
      identity,
      publishData: async (payload, options) => {
        this.sent.push({ payload, options });
        for (const peer of this.peers) {
          if (
            options.destinationIdentities &&
            !options.destinationIdentities.includes(peer.localParticipant.identity)
          )
            continue;
          peer.emit(RoomEvent.DataReceived, payload, { identity }, undefined, options.topic);
        }
      },
    };
  }
}

const events = () => ({ changed: vi.fn(), lowered: vi.fn(), muted: vi.fn() });

const made: CallSignals[] = [];

function call(names: string[], mayModerate?: (identity: string) => boolean) {
  const rooms = names.map((name) => new FakeRoom(name));
  for (const room of rooms) room.peers = rooms.filter((other) => other !== room);
  const people = rooms.map((room) => {
    const heard = events();
    const signals = new CallSignals(room as unknown as Room, heard, mayModerate);
    made.push(signals);
    return { room, heard, signals };
  });
  return { people };
}

afterEach(() => {
  for (const signals of made.splice(0)) signals.dispose();
  vi.useRealTimers();
});

it("shows raised hands to everyone in the order they went up, and lowers them again", () => {
  const {
    people: [ana, ben, cy],
  } = call(["ana", "ben", "cy"]);
  ben.signals.setHand(true);
  ana.signals.setHand(true);
  const hands = cy.signals.current().hands;
  expect([...hands.keys()]).toEqual(["ben", "ana"]);
  expect(hands.get("ben")!).toBeLessThanOrEqual(hands.get("ana")!);
  ben.signals.setHand(false);
  expect(cy.signals.current().hands.has("ben")).toBe(false);
  expect(ana.signals.current().hands.has("ana")).toBe(true);
});

it("tells everyone who deafened themselves and when they hear again", () => {
  const {
    people: [ana, ben],
  } = call(["ana", "ben"]);
  ana.signals.setDeaf(true);
  expect(ana.signals.current().deaf.has("ana")).toBe(true);
  expect(ben.signals.current().deaf.has("ana")).toBe(true);
  ana.signals.setDeaf(false);
  expect(ben.signals.current().deaf.has("ana")).toBe(false);
});

it("shows only the call's own reactions, briefly, and not faster than one at a time", async () => {
  const {
    people: [ana, ben],
  } = call(["ana", "ben"]);
  ana.signals.react("🦄");
  expect(ben.signals.current().reactions.size).toBe(0);
  expect(ana.room.sent).toHaveLength(0);

  ana.signals.react("👍");
  ana.signals.react("🎉");
  expect(ben.signals.current().reactions.get("ana")?.emoji).toBe("👍");
  expect(ana.signals.current().reactions.get("ana")?.emoji).toBe("👍");

  await new Promise((resolve) => setTimeout(resolve, 2500));
  expect(ben.signals.current().reactions.has("ana")).toBe(false);
  expect(ana.signals.current().reactions.has("ana")).toBe(false);
});

it("forgets someone's hand and deafness when they leave the call", () => {
  const {
    people: [ana, ben],
  } = call(["ana", "ben"]);
  ana.signals.setHand(true);
  ana.signals.setDeaf(true);
  ana.signals.react("👏");
  expect(ben.signals.current().hands.has("ana")).toBe(true);
  ben.room.emit(RoomEvent.ParticipantDisconnected, { identity: "ana" });
  const view = ben.signals.current();
  expect(view.hands.has("ana")).toBe(false);
  expect(view.deaf.has("ana")).toBe(false);
  expect(view.reactions.has("ana")).toBe(false);
});

it("tells someone who joins late about a raised hand and deafness", () => {
  const ana = new FakeRoom("ana");
  const anaSignals = new CallSignals(ana as unknown as Room, events());
  made.push(anaSignals);
  anaSignals.setHand(true);
  anaSignals.setDeaf(true);

  const ben = new FakeRoom("ben");
  const benSignals = new CallSignals(ben as unknown as Room, events());
  made.push(benSignals);
  ana.peers = [ben];
  ben.peers = [ana];
  ana.emit(RoomEvent.ParticipantConnected, { identity: "ben" });
  const view = benSignals.current();
  expect(view.hands.has("ana")).toBe(true);
  expect(view.deaf.has("ana")).toBe(true);
});

it("ignores data on other topics, from nobody, or that isn't a signal", () => {
  const {
    people: [ana, ben],
  } = call(["ana", "ben"]);
  const changed = ben.heard.changed;
  ben.room.emit(
    RoomEvent.DataReceived,
    new Uint8Array([1, 2, 3]),
    { identity: "ana" },
    undefined,
    "chat",
  );
  ben.room.emit(
    RoomEvent.DataReceived,
    new Uint8Array([1, 2, 3]),
    undefined,
    undefined,
    "misty.signals",
  );
  ben.room.emit(
    RoomEvent.DataReceived,
    new Uint8Array(40),
    { identity: "ana" },
    undefined,
    "misty.signals",
  );

  const encode = (value: unknown) => new TextEncoder().encode(JSON.stringify(value));
  for (const value of [null, { t: "hand" }, { t: "deaf", on: "yes" }, { t: "unknown" }])
    ben.room.emit(
      RoomEvent.DataReceived,
      encode(value),
      { identity: "ana" },
      undefined,
      "misty.signals",
    );
  expect(changed).not.toHaveBeenCalled();

  ben.room.emit(
    RoomEvent.DataReceived,
    encode({ t: "hand", up: true, at: 5 }),
    { identity: "ana" },
    undefined,
    "misty.signals",
  );
  expect(ben.signals.current().hands.get("ana")).toBe(5);
  expect(ana.heard.changed).not.toHaveBeenCalled();
});

it("hears a moderator only for their own hand, and never itself as a moderator", () => {
  const {
    people: [ana, ben],
  } = call(["ana", "ben"], () => true);
  ana.signals.lowerHandOf("ben");
  expect(ben.heard.lowered).not.toHaveBeenCalled();

  ben.signals.setHand(true);
  ana.signals.lowerHandOf("ben");
  expect(ben.heard.lowered).toHaveBeenCalledTimes(1);
  expect(ben.signals.current().hands.has("ben")).toBe(false);
  expect(ana.signals.current().hands.has("ben")).toBe(false);
});

it("stops hearing and sending anything once it is put away", () => {
  const {
    people: [ana, ben],
  } = call(["ana", "ben"]);
  ben.signals.dispose();
  ana.signals.setHand(true);
  expect(ben.heard.changed).not.toHaveBeenCalled();
  expect(ben.room.listenerCount(RoomEvent.DataReceived)).toBe(0);
  ben.signals.setDeaf(true);
  expect(ben.signals.current().deaf.size).toBe(0);
});

it("keeps quiet when sending fails", () => {
  const room = new FakeRoom("ana");
  room.localParticipant.publishData = () => Promise.reject(new Error("gone"));
  const signals = new CallSignals(room as unknown as Room, events());
  made.push(signals);
  signals.setHand(true);
  expect(signals.current().hands.has("ana")).toBe(true);
});
