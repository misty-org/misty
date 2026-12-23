import { EventEmitter } from "events";
import { RoomEvent, type Room } from "livekit-client";
import { expect, it, vi } from "vitest";
import { CallSignals } from "@misty/work/calls/call_signals";

class FakeRoom extends EventEmitter {
  peers: FakeRoom[] = [];
  localParticipant: {
    identity: string;
    publishData(payload: Uint8Array, options: { topic?: string }): Promise<void>;
  };

  constructor(identity: string) {
    super();
    this.localParticipant = {
      identity,
      publishData: async (payload, options) => {
        for (const peer of this.peers)
          peer.emit(RoomEvent.DataReceived, payload, { identity }, undefined, options.topic);
      },
    };
  }
}

function pair(mayModerate?: (identity: string) => boolean) {
  const ana = new FakeRoom("ana");
  const ben = new FakeRoom("ben");
  ana.peers = [ben];
  ben.peers = [ana];
  const events = () => ({ changed: vi.fn(), lowered: vi.fn(), muted: vi.fn() });
  const anaEvents = events();
  const benEvents = events();
  const anaSignals = new CallSignals(ana as unknown as Room, anaEvents);
  const benSignals = new CallSignals(ben as unknown as Room, benEvents, mayModerate);
  return { anaSignals, benSignals, anaEvents, benEvents };
}

it("takes a mute or a lowered hand only from someone who may moderate", () => {
  const nobody = pair();
  nobody.benSignals.setHand(true);
  nobody.anaSignals.tellMuted("ben");
  nobody.anaSignals.lowerHandOf("ben");
  expect(nobody.benEvents.muted).not.toHaveBeenCalled();
  expect(nobody.benEvents.lowered).not.toHaveBeenCalled();

  const moderated = pair((identity) => identity === "ana");
  moderated.benSignals.setHand(true);
  moderated.anaSignals.tellMuted("ben");
  moderated.anaSignals.lowerHandOf("ben");
  expect(moderated.benEvents.muted).toHaveBeenCalledTimes(1);
  expect(moderated.benEvents.lowered).toHaveBeenCalledTimes(1);
});
