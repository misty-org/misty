import { EventEmitter } from "events";
import { RoomEvent, type Room } from "livekit-client";
import { afterEach, expect, it, vi } from "vitest";
import { CallSignals } from "./call_signals";
import { settleCrypto } from "./crypto_settle.test_helper";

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

const newKey = () => crypto.getRandomValues(new Uint8Array(32));
const events = () => ({ changed: vi.fn(), lowered: vi.fn(), muted: vi.fn() });
const settle = () => settleCrypto();

const made: CallSignals[] = [];

function call(names: string[], mayModerate?: (identity: string) => boolean) {
  const key = newKey();
  const rooms = names.map((name) => new FakeRoom(name));
  for (const room of rooms) room.peers = rooms.filter((other) => other !== room);
  const people = rooms.map((room) => {
    const heard = events();
    const signals = new CallSignals(room as unknown as Room, key, heard, mayModerate);
    made.push(signals);
    return { room, heard, signals };
  });
  return { key, people };
}

afterEach(() => {
  for (const signals of made.splice(0)) signals.dispose();
  vi.useRealTimers();
});

it("shows raised hands to everyone in the order they went up, and lowers them again", async () => {
  const {
    people: [ana, ben, cy],
  } = call(["ana", "ben", "cy"]);
  ben.signals.setHand(true);
  await settle();
  ana.signals.setHand(true);
  await settle();
  const hands = cy.signals.current().hands;
  expect([...hands.keys()]).toEqual(["ben", "ana"]);
  expect(hands.get("ben")!).toBeLessThanOrEqual(hands.get("ana")!);
  ben.signals.setHand(false);
  await settle();
  expect(cy.signals.current().hands.has("ben")).toBe(false);
  expect(ana.signals.current().hands.has("ana")).toBe(true);
});

it("tells everyone who deafened themselves and when they hear again", async () => {
  const {
    people: [ana, ben],
  } = call(["ana", "ben"]);
  ana.signals.setDeaf(true);
  await settle();
  expect(ana.signals.current().deaf.has("ana")).toBe(true);
  expect(ben.signals.current().deaf.has("ana")).toBe(true);
  ana.signals.setDeaf(false);
  await settle();
  expect(ben.signals.current().deaf.has("ana")).toBe(false);
});

it("shows only the call's own reactions, briefly, and not faster than one at a time", async () => {
  const {
    people: [ana, ben],
  } = call(["ana", "ben"]);
  ana.signals.react("🦄");
  await settle();
  expect(ben.signals.current().reactions.size).toBe(0);
  expect(ana.room.sent).toHaveLength(0);

  ana.signals.react("👍");
  await settle();
  ana.signals.react("🎉");
  await settle();
  expect(ben.signals.current().reactions.get("ana")?.emoji).toBe("👍");
  expect(ana.signals.current().reactions.get("ana")?.emoji).toBe("👍");

  await new Promise((resolve) => setTimeout(resolve, 2500));
  expect(ben.signals.current().reactions.has("ana")).toBe(false);
  expect(ana.signals.current().reactions.has("ana")).toBe(false);
});

it("sends captions only to those who want them, keeping the last three lines a while", async () => {
  const {
    people: [ana, ben, cy],
  } = call(["ana", "ben", "cy"]);
  ana.signals.say("Nobody is listening");
  expect(ana.room.sent).toHaveLength(0);

  ben.signals.setCaptions(true);
  await settle();
  expect(ana.signals.current().captionsWanted.has("ben")).toBe(true);

  for (const line of ["one", "two", "three", "  four  ", "   "]) {
    ana.signals.say(line);
    await settle();
  }
  expect(ben.signals.current().captions.map((line) => line.text)).toEqual(["two", "three", "four"]);
  expect(ben.signals.current().captions.every((line) => line.person === "ana")).toBe(true);
  expect(cy.signals.current().captions).toHaveLength(0);
  expect(ana.room.sent.at(-1)?.options.destinationIdentities).toEqual(["ben"]);

  ben.signals.setCaptions(true);
  ben.signals.say("I hear myself");
  await settle();
  expect(ben.signals.current().captions.at(-1)).toMatchObject({
    person: "ben",
    text: "I hear myself",
  });

  ben.signals.setCaptions(false);
  await settle();
  expect(ana.signals.current().captionsWanted.has("ben")).toBe(false);
});

it("drops captions after a few seconds", async () => {
  vi.useFakeTimers({ toFake: ["setTimeout", "clearTimeout"] });
  const room = new FakeRoom("ana");
  const heard = events();
  const signals = new CallSignals(room as unknown as Room, newKey(), heard);
  made.push(signals);
  signals.setCaptions(true);
  signals.say("Hello there");
  expect(signals.current().captions).toHaveLength(1);
  vi.advanceTimersByTime(7000);
  expect(signals.current().captions).toHaveLength(0);
});

it("forgets someone's hand, deafness and captions when they leave the call", async () => {
  const {
    people: [ana, ben],
  } = call(["ana", "ben"]);
  ana.signals.setHand(true);
  ana.signals.setDeaf(true);
  ana.signals.setCaptions(true);
  ana.signals.react("👏");
  await settle();
  expect(ben.signals.current().hands.has("ana")).toBe(true);
  ben.room.emit(RoomEvent.ParticipantDisconnected, { identity: "ana" });
  const view = ben.signals.current();
  expect(view.hands.has("ana")).toBe(false);
  expect(view.deaf.has("ana")).toBe(false);
  expect(view.captionsWanted.has("ana")).toBe(false);
  expect(view.reactions.has("ana")).toBe(false);
});

it("tells someone who joins late about a raised hand, deafness and captions", async () => {
  const key = newKey();
  const ana = new FakeRoom("ana");
  const anaSignals = new CallSignals(ana as unknown as Room, key, events());
  made.push(anaSignals);
  anaSignals.setHand(true);
  anaSignals.setDeaf(true);
  anaSignals.setCaptions(true);
  await settle();

  const ben = new FakeRoom("ben");
  const benSignals = new CallSignals(ben as unknown as Room, key, events());
  made.push(benSignals);
  ana.peers = [ben];
  ben.peers = [ana];
  ana.emit(RoomEvent.ParticipantConnected, { identity: "ben" });
  await settle();
  const view = benSignals.current();
  expect(view.hands.has("ana")).toBe(true);
  expect(view.deaf.has("ana")).toBe(true);
  expect(view.captionsWanted.has("ana")).toBe(true);
});

it("ignores data on other topics, from nobody, or that isn't a signal", async () => {
  const {
    key,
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

  const cipher = await crypto.subtle.importKey("raw", key, { name: "AES-GCM" }, false, ["encrypt"]);
  const seal = async (value: unknown) => {
    const iv = crypto.getRandomValues(new Uint8Array(12));
    const sealed = new Uint8Array(
      await crypto.subtle.encrypt(
        { name: "AES-GCM", iv },
        cipher,
        new TextEncoder().encode(JSON.stringify(value)),
      ),
    );
    const payload = new Uint8Array(12 + sealed.length);
    payload.set(iv);
    payload.set(sealed, 12);
    return payload;
  };
  for (const value of [
    null,
    { t: "hand" },
    { t: "deaf", on: "yes" },
    { t: "said", text: "   " },
    { t: "unknown" },
  ])
    ben.room.emit(
      RoomEvent.DataReceived,
      await seal(value),
      { identity: "ana" },
      undefined,
      "misty.signals",
    );
  await settle();
  expect(changed).not.toHaveBeenCalled();

  ben.room.emit(
    RoomEvent.DataReceived,
    await seal({ t: "hand", up: true, at: 5 }),
    { identity: "ana" },
    undefined,
    "misty.signals",
  );
  await settle();
  expect(ben.signals.current().hands.get("ana")).toBe(5);
  expect(ana.heard.changed).not.toHaveBeenCalled();
});

it("hears a moderator only for their own hand, and never itself as a moderator", async () => {
  const {
    people: [ana, ben],
  } = call(["ana", "ben"], () => true);
  ana.signals.lowerHandOf("ben");
  await settle();
  expect(ben.heard.lowered).not.toHaveBeenCalled();

  ben.signals.setHand(true);
  ana.signals.lowerHandOf("ben");
  await settle();
  expect(ben.heard.lowered).toHaveBeenCalledTimes(1);
  expect(ben.signals.current().hands.has("ben")).toBe(false);
  expect(ana.signals.current().hands.has("ben")).toBe(false);
});

it("stops hearing and sending anything once it is put away", async () => {
  const {
    people: [ana, ben],
  } = call(["ana", "ben"]);
  ben.signals.dispose();
  ana.signals.setHand(true);
  await settle();
  expect(ben.heard.changed).not.toHaveBeenCalled();
  expect(ben.room.listenerCount(RoomEvent.DataReceived)).toBe(0);
  ben.signals.setKey(newKey());
  ben.signals.setDeaf(true);
  expect(ben.signals.current().deaf.size).toBe(0);
});

it("keeps quiet when sending fails", async () => {
  const room = new FakeRoom("ana");
  room.localParticipant.publishData = () => Promise.reject(new Error("gone"));
  const signals = new CallSignals(room as unknown as Room, newKey(), events());
  made.push(signals);
  signals.setHand(true);
  await settle();
  expect(signals.current().hands.has("ana")).toBe(true);
});
