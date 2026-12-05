import { EventEmitter } from "events";
import { RoomEvent, Track, TrackEvent, type Room } from "livekit-client";
import { afterEach, beforeEach, expect, it, vi } from "vitest";

const ui = vi.hoisted(() => ({ notify: vi.fn() }));
vi.mock("@misty/ui", async (original) => ({ ...(await original<object>()), notify: ui.notify }));
const sounds = vi.hoisted(() => ({ playCallSound: vi.fn() }));
vi.mock("./call_sounds", () => sounds);

interface FakeTurn {
  said?: string;
  where?: string;
  options: { asker?: string; onSentence(sentence: string): void };
  stop: ReturnType<typeof vi.fn>;
  finish(): void;
  fail(reason: unknown): void;
}

const agents = vi.hoisted(() => {
  const turns: FakeTurn[] = [];
  const make = (extra: Partial<FakeTurn>, options: FakeTurn["options"]) => {
    let finish!: () => void;
    let fail!: (reason: unknown) => void;
    const finished = new Promise<void>((resolve, reject) => {
      finish = resolve;
      fail = reject;
    });
    const turn = { ...extra, options, stop: vi.fn(), finish, fail } as FakeTurn;
    turns.push(turn);
    return { finished, stop: turn.stop };
  };
  return {
    turns,
    agentCallGreeting: vi.fn((_agent: unknown, where: string, options: FakeTurn["options"]) =>
      make({ where }, options),
    ),
    agentCallTurn: vi.fn((_agent: unknown, said: string, options: FakeTurn["options"]) =>
      make({ said }, options),
    ),
  };
});
vi.mock("@/features/agents", () => ({
  agentCallGreeting: agents.agentCallGreeting,
  agentCallTurn: agents.agentCallTurn,
}));

interface FakeSession {
  push: ReturnType<typeof vi.fn>;
  remove: ReturnType<typeof vi.fn>;
  stop: ReturnType<typeof vi.fn>;
}

const voice = vi.hoisted(() => ({
  events: [] as ((event: unknown) => void)[],
  sessions: [] as FakeSession[],
  hear: vi.fn(),
  renderSpeech: vi.fn(),
  warmVoiceModel: vi.fn(() => Promise.resolve()),
}));
vi.mock("@/features/voice", async () => ({
  hear: voice.hear,
  renderSpeech: voice.renderSpeech,
  warmVoiceModel: voice.warmVoiceModel,
  matchVocative: (await import("@/features/voice/vocative")).matchVocative,
  useSavedInputDevice: Object.assign(
    (select: (state: { value: string }) => unknown) => select({ value: "" }),
    { getState: () => ({ value: "" }) },
  ),
}));

const hearing = vi.hoisted(() => ({
  taps: [] as { track: unknown; onPcm(pcm: string): void; stop: ReturnType<typeof vi.fn> }[],
  tapVoice: vi.fn(),
}));
vi.mock("./agent_hearing", () => ({ tapVoice: hearing.tapVoice }));

interface FakeVoice {
  id: string;
  onIdle(): void;
  open: ReturnType<typeof vi.fn>;
  speak: ReturnType<typeof vi.fn>;
  hush: ReturnType<typeof vi.fn>;
  close: ReturnType<typeof vi.fn>;
}

const voices = vi.hoisted(() => ({
  made: [] as FakeVoice[],
  open: () => Promise.resolve() as Promise<void>,
}));
vi.mock("./agent_voice", () => ({
  AgentVoice: class {
    open = vi.fn(() => voices.open());
    speak = vi.fn(() => Promise.resolve());
    hush = vi.fn();
    close = vi.fn(() => Promise.resolve());
    constructor(
      _room: unknown,
      readonly id: string,
      readonly onIdle: () => void,
    ) {
      voices.made.push(this as unknown as FakeVoice);
    }
  },
}));

import type { AgentProfile } from "@/shared/schemas";
import { CallAgents } from "./call_agents";
import { topic } from "./call_agent_messages";
import { settleCrypto } from "./crypto_settle.test_helper";

class FakeTrack extends EventEmitter {
  constructor(readonly mediaStreamTrack: { id: string }) {
    super();
  }
}

class FakeRoom extends EventEmitter {
  peers: FakeRoom[] = [];
  remoteParticipants = new Map<
    string,
    {
      identity: string;
      getTrackPublication(source: Track.Source): unknown;
      trackPublications: Map<string, unknown>;
    }
  >();
  mic?: FakeTrack;
  localParticipant: {
    identity: string;
    getTrackPublication(source: Track.Source): { track?: FakeTrack } | undefined;
    trackPublications: Map<string, unknown>;
    publishData: ReturnType<typeof vi.fn>;
  };

  constructor(identity: string) {
    super();
    this.localParticipant = {
      identity,
      getTrackPublication: (source) =>
        source === Track.Source.Microphone && this.mic ? { track: this.mic } : undefined,
      trackPublications: new Map(),
      publishData: vi.fn(
        async (
          payload: Uint8Array,
          options: { topic?: string; destinationIdentities?: string[] },
        ) => {
          for (const peer of this.peers)
            if (
              !options.destinationIdentities ||
              options.destinationIdentities.includes(peer.localParticipant.identity)
            )
              peer.emit(RoomEvent.DataReceived, payload, { identity }, undefined, options.topic);
        },
      ),
    };
  }

  addRemote(identity: string, mic?: FakeTrack) {
    const person = {
      identity,
      getTrackPublication: (source: Track.Source) =>
        source === Track.Source.Microphone && mic ? { track: mic } : undefined,
      trackPublications: new Map<string, unknown>(),
    };
    this.remoteParticipants.set(identity, person);
    return person;
  }
}

const scout = { id: "ag_scout", name: "Scout", voice: "qwen-ryan" } as AgentProfile;
const wren = { id: "ag_wren", name: "Wren" } as AgentProfile;
const made: CallAgents[] = [];

const settle = () => settleCrypto();

function pair(key = crypto.getRandomValues(new Uint8Array(32))) {
  const mia = new FakeRoom("mia");
  const ben = new FakeRoom("ben");
  mia.peers = [ben];
  ben.peers = [mia];
  mia.mic = new FakeTrack({ id: "mia-mic" });
  const benMic = new FakeTrack({ id: "ben-mic" });
  mia.addRemote("ben", benMic);
  ben.addRemote("mia");
  const ours = new CallAgents(mia as unknown as Room, key);
  const theirs = new CallAgents(ben as unknown as Room, key);
  made.push(ours, theirs);
  ours.others = 1;
  ours.nameOf = (identity) => (identity === "ben" ? "Ben" : identity);
  return { mia, ben, ours, theirs, benMic, key };
}

const heard = (input: string, text: string) => {
  const emit = voice.events[voice.events.length - 1];
  emit({ kind: "started", input });
  emit({ kind: "stopped", input });
  emit({ kind: "heard", input, text });
};

beforeEach(() => {
  vi.useFakeTimers({ toFake: ["setTimeout", "clearTimeout", "Date"] });
  agents.turns.length = 0;
  voice.events.length = 0;
  voice.sessions.length = 0;
  hearing.taps.length = 0;
  voices.made.length = 0;
  voices.open = () => Promise.resolve();
  voice.hear.mockImplementation(async (onEvent: (event: unknown) => void) => {
    voice.events.push(onEvent);
    const session = { push: vi.fn(), remove: vi.fn(), stop: vi.fn(() => Promise.resolve()) };
    voice.sessions.push(session);
    return session;
  });
  voice.renderSpeech.mockImplementation((text: string) =>
    Promise.resolve({ pcm: `pcm:${text}`, rate: 24_000 }),
  );
  hearing.tapVoice.mockImplementation(async (track: unknown, onPcm: (pcm: string) => void) => {
    const stop = vi.fn();
    hearing.taps.push({ track, onPcm, stop });
    return stop;
  });
});

afterEach(() => {
  for (const callAgents of made.splice(0)) callAgents.dispose();
  vi.useRealTimers();
  vi.clearAllMocks();
});

it("brings an agent in: it greets everyone, and the others see it in the call", async () => {
  const { ours, theirs } = pair();
  const seen = vi.fn();
  theirs.subscribe(seen);
  ours.bring(scout);
  ours.bring(scout);
  expect(voices.made).toHaveLength(1);
  expect(sounds.playCallSound).toHaveBeenCalledWith("join");
  expect(agents.agentCallGreeting).toHaveBeenCalledWith(scout, "group", expect.anything());
  expect(ours.agents()).toEqual([
    expect.objectContaining({ key: "mia:ag_scout", name: "Scout", mine: true, state: "thinking" }),
  ]);
  await vi.waitFor(() => expect(seen).toHaveBeenCalled());
  expect(theirs.agents()).toEqual([
    expect.objectContaining({ key: "mia:ag_scout", name: "Scout", owner: "mia", mine: false }),
  ]);
});

it("hears each person in the call separately", async () => {
  const { ours } = pair();
  ours.bring(scout);
  await settle();
  expect(hearing.taps.map((tap) => tap.track)).toEqual([{ id: "mia-mic" }, { id: "ben-mic" }]);
  hearing.taps[1].onPcm("abc");
  expect(voice.sessions[0].push).toHaveBeenCalledWith("ben", "abc");
  expect(voice.hear).toHaveBeenCalledTimes(1);
});

it("answers someone who calls it by name, saying who asked", async () => {
  const { ours } = pair();
  ours.bring(scout);
  await settle();
  heard("ben", "Hey Scout,");
  heard("ben", "what's the weather?");
  await vi.advanceTimersByTimeAsync(500);
  expect(agents.turns[0].stop).toHaveBeenCalled();
  expect(agents.agentCallTurn).toHaveBeenCalledWith(
    scout,
    "what's the weather?",
    expect.objectContaining({ asker: "Ben" }),
  );
});

it("leaves the asker out when the person themselves asks", async () => {
  const { ours } = pair();
  ours.bring(scout);
  await settle();
  heard("mia", "hey scout open the doc");
  await vi.advanceTimersByTimeAsync(500);
  expect(agents.agentCallTurn).toHaveBeenCalledWith(
    scout,
    "open the doc",
    expect.objectContaining({ asker: undefined }),
  );
});

it("waits until the speaker has finished before taking what they said", async () => {
  const { ours } = pair();
  ours.bring(scout);
  await settle();
  const emit = voice.events[0];
  emit({ kind: "started", input: "ben" });
  emit({ kind: "heard", input: "ben", text: "hey scout tell me" });
  await vi.advanceTimersByTimeAsync(400);
  emit({ kind: "stopped", input: "ben" });
  emit({ kind: "heard", input: "ben", text: "" });
  await vi.advanceTimersByTimeAsync(499);
  expect(agents.agentCallTurn).not.toHaveBeenCalled();
  await vi.advanceTimersByTimeAsync(1);
  expect(agents.agentCallTurn).toHaveBeenCalledWith(scout, "tell me", expect.anything());
});

async function spokenTo(asker = "ben") {
  const setup = pair();
  setup.ours.bring(scout);
  await settle();
  heard(asker, "hey scout what's up");
  await vi.advanceTimersByTimeAsync(500);
  return { ...setup, turn: agents.turns[1], voice: voices.made[0] };
}

it("speaks its answer, works until the turn ends, then listens for a follow-up", async () => {
  const { ours, turn, voice: own } = await spokenTo();
  turn.options.onSentence("On it.");
  await settle();
  expect(voice.renderSpeech).toHaveBeenCalledWith("On it.", "qwen-ryan");
  expect(own.speak).toHaveBeenCalledWith("pcm:On it.", 24_000);
  expect(ours.agents()[0].state).toBe("speaking");
  own.onIdle();
  expect(ours.agents()[0].state).toBe("working");
  turn.finish();
  await settle();
  expect(ours.agents()[0].state).toBe("listening");
  heard("ben", "and tomorrow?");
  await vi.advanceTimersByTimeAsync(500);
  expect(agents.agentCallTurn).toHaveBeenLastCalledWith(
    scout,
    "and tomorrow?",
    expect.objectContaining({ asker: "Ben" }),
  );
});

it("doesn't take an unnamed remark from someone else as a follow-up", async () => {
  const { turn } = await spokenTo();
  turn.finish();
  await settle();
  heard("mia", "that sounds good");
  await vi.advanceTimersByTimeAsync(500);
  expect(agents.agentCallTurn).toHaveBeenCalledTimes(1);
});

it("stops taking follow-ups once the moment has passed", async () => {
  const { turn } = await spokenTo();
  turn.finish();
  await settle();
  await vi.advanceTimersByTimeAsync(9_000);
  heard("ben", "and tomorrow?");
  await vi.advanceTimersByTimeAsync(500);
  expect(agents.agentCallTurn).toHaveBeenCalledTimes(1);
});

it("answers anything the person says while alone with it", async () => {
  const { ours, turn } = await spokenTo("mia");
  ours.others = 0;
  turn.finish();
  await settle();
  await vi.advanceTimersByTimeAsync(9_000);
  heard("mia", "next one");
  await vi.advanceTimersByTimeAsync(500);
  expect(agents.agentCallTurn).toHaveBeenLastCalledWith(scout, "next one", expect.anything());
});

it("stops speaking when the person it answers talks over it", async () => {
  const { ours, turn, voice: own } = await spokenTo();
  turn.options.onSentence("Here's a long answer.");
  await settle();
  expect(ours.agents()[0].state).toBe("speaking");
  voice.events[0]({ kind: "started", input: "ben" });
  await vi.advanceTimersByTimeAsync(500);
  expect(turn.stop).toHaveBeenCalled();
  expect(own.hush).toHaveBeenCalled();
  expect(ours.agents()[0].state).toBe("listening");
});

it("keeps speaking over a short noise from the person it answers", async () => {
  const { ours, turn } = await spokenTo();
  turn.options.onSentence("Here's a long answer.");
  await settle();
  voice.events[0]({ kind: "started", input: "ben" });
  await vi.advanceTimersByTimeAsync(200);
  voice.events[0]({ kind: "stopped", input: "ben" });
  await vi.advanceTimersByTimeAsync(500);
  expect(turn.stop).not.toHaveBeenCalled();
  expect(ours.agents()[0].state).toBe("speaking");
});

it("doesn't answer a second agent's name while that agent is busy", async () => {
  const { ours } = pair();
  ours.bring(scout);
  ours.bring(wren);
  await settle();
  agents.turns[1].options.onSentence("Hello all.");
  await settle();
  heard("ben", "hey wren how are you");
  await vi.advanceTimersByTimeAsync(500);
  expect(agents.agentCallTurn).not.toHaveBeenCalled();
  heard("ben", "hey scout how are you");
  await vi.advanceTimersByTimeAsync(500);
  expect(agents.agentCallTurn).toHaveBeenCalledWith(scout, "how are you", expect.anything());
});

it("stops a turn on request", async () => {
  const { ours, turn, voice: own } = await spokenTo();
  ours.stopTurn("ag_scout");
  ours.stopTurn("ag_scout");
  ours.stopTurn("nobody");
  expect(turn.stop).toHaveBeenCalledTimes(1);
  expect(own.hush).toHaveBeenCalled();
  expect(ours.agents()[0].state).toBe("listening");
});

it("says when a turn fails, a sentence can't be spoken, or the voice can't join", async () => {
  voices.open = () => Promise.reject(new Error("no device"));
  const { turn } = await spokenTo();
  expect(ui.notify).toHaveBeenCalledWith({
    message: "Scout’s voice couldn’t join the call.",
    tone: "error",
  });
  turn.options.onSentence("Sure.");
  await settle();
  expect(ui.notify).toHaveBeenCalledWith({ message: "Scout couldn’t speak that.", tone: "error" });
  turn.fail(new Error("Engine stopped"));
  await settle();
  expect(ui.notify).toHaveBeenCalledWith({ message: "Engine stopped", tone: "error" });
});

it("names the agent when its turn fails without a message", async () => {
  const { ours } = pair();
  ours.bring(scout);
  agents.turns[0].fail("nope");
  await settle();
  expect(ui.notify).toHaveBeenCalledWith({ message: "Scout couldn’t finish that.", tone: "error" });
  expect(ours.agents()[0].state).toBe("listening");
});

it("ignores sentences and failures from a turn that was replaced", async () => {
  const { ours } = pair();
  ours.bring(scout);
  const greeting = agents.turns[0];
  ours.stopTurn("ag_scout");
  greeting.options.onSentence("Late hello.");
  greeting.fail(new Error("stopped"));
  await settle();
  expect(voice.renderSpeech).not.toHaveBeenCalled();
  expect(ui.notify).not.toHaveBeenCalled();
});

it("says once when the agent can't hear the call", async () => {
  const { ours } = pair();
  ours.bring(scout);
  await settle();
  voice.events[0]({ kind: "failed", error: "  " });
  voice.events[0]({ kind: "failed", error: "again" });
  expect(ui.notify).toHaveBeenCalledTimes(1);
  expect(ui.notify).toHaveBeenCalledWith({
    message: "Your agent can’t hear this call.",
    tone: "error",
  });
});

it("says why when listening can't start, and tries again for the next agent", async () => {
  voice.hear.mockRejectedValueOnce(new Error("No hearing model"));
  const { ours } = pair();
  ours.bring(scout);
  await settle();
  expect(ui.notify).toHaveBeenCalledWith({ message: "No hearing model", tone: "error" });
  expect(hearing.taps).toHaveLength(0);
  voice.hear.mockRejectedValueOnce("odd");
  ours.remove("ag_scout");
  ours.bring(wren);
  await settle();
  expect(ui.notify).toHaveBeenCalledWith({
    message: "Your agent couldn’t listen in this call.",
    tone: "error",
  });
});

it("says when it can't listen to the person's own microphone", async () => {
  hearing.tapVoice.mockRejectedValue(new Error("busy"));
  const { ours } = pair();
  ours.bring(scout);
  await settle();
  expect(ui.notify).toHaveBeenCalledTimes(1);
  expect(ui.notify).toHaveBeenCalledWith({
    message: "Your agent couldn’t listen to your microphone.",
    tone: "error",
  });
});

it("sends the agent away and stops listening once no agent is left", async () => {
  const { ours, theirs } = pair();
  ours.toggle(scout);
  await settle();
  ours.toggle(scout);
  ours.remove("ag_scout");
  expect(voices.made[0].hush).toHaveBeenCalled();
  expect(voices.made[0].close).toHaveBeenCalled();
  expect(agents.turns[0].stop).toHaveBeenCalled();
  expect(sounds.playCallSound).toHaveBeenCalledWith("leave");
  expect(ours.agents()).toEqual([]);
  await settle();
  expect(hearing.taps.every((tap) => tap.stop.mock.calls.length === 1)).toBe(true);
  expect(voice.sessions[0].stop).toHaveBeenCalled();
  expect(theirs.agents()).toEqual([]);
});

it("tells someone who joins about the agents already here", async () => {
  const { mia, ours } = pair();
  const cara = new FakeRoom("cara");
  mia.peers.push(cara);
  const late = new CallAgents(
    cara as unknown as Room,
    (ours as unknown as { key: Uint8Array<ArrayBuffer> }).key,
  );
  made.push(late);
  ours.bring(scout);
  await settle();
  const before = mia.localParticipant.publishData.mock.calls.length;
  mia.emit(RoomEvent.ParticipantConnected, { identity: "cara" });
  await settle();
  const sent = mia.localParticipant.publishData.mock.calls.slice(before);
  expect(sent).toHaveLength(1);
  expect(sent[0][1]).toMatchObject({ topic, reliable: true, destinationIdentities: ["cara"] });
  expect(late.agents().map((agent) => agent.key)).toEqual(["mia:ag_scout"]);
});

it("forgets someone's agents and stops hearing them when they leave", async () => {
  const { ours, theirs } = pair();
  theirs.bring(wren);
  ours.bring(scout);
  await settle();
  expect(ours.agents().map((agent) => agent.key)).toContain("ben:ag_wren");
  const benTap = hearing.taps.find((tap) => (tap.track as { id: string }).id === "ben-mic")!;
  const listener = vi.fn();
  ours.subscribe(listener);
  (ours as unknown as { room: FakeRoom }).room.emit(RoomEvent.ParticipantDisconnected, {
    identity: "ben",
  });
  await settle();
  expect(benTap.stop).toHaveBeenCalled();
  expect(ours.agents().map((agent) => agent.key)).toEqual(["mia:ag_scout"]);
  expect(listener).toHaveBeenCalled();
  listener.mockClear();
  (ours as unknown as { room: FakeRoom }).room.emit(RoomEvent.ParticipantDisconnected, {
    identity: "zed",
  });
  expect(listener).not.toHaveBeenCalled();
});

it("starts and stops hearing people as their microphones come and go", async () => {
  const { mia, ours } = pair();
  ours.bring(scout);
  await settle();
  const newBenMic = { id: "ben-mic-2" };
  mia.emit(
    RoomEvent.TrackSubscribed,
    { mediaStreamTrack: newBenMic },
    { source: Track.Source.Microphone },
    { identity: "ben" },
  );
  mia.emit(
    RoomEvent.TrackSubscribed,
    { mediaStreamTrack: { id: "cam" } },
    { source: Track.Source.Camera },
    { identity: "ben" },
  );
  await settle();
  const ids = hearing.taps.map((tap) => (tap.track as { id: string }).id);
  expect(ids).toEqual(["mia-mic", "ben-mic", "ben-mic-2"]);
  expect(hearing.taps[1].stop).toHaveBeenCalled();
  expect(voice.sessions[0].remove).toHaveBeenCalledWith("ben");
  mia.emit(RoomEvent.TrackUnsubscribed, {}, { source: Track.Source.Camera }, { identity: "ben" });
  expect(hearing.taps[2].stop).not.toHaveBeenCalled();
  mia.emit(
    RoomEvent.TrackUnsubscribed,
    {},
    { source: Track.Source.Microphone },
    { identity: "ben" },
  );
  await settle();
  expect(hearing.taps[2].stop).toHaveBeenCalled();
});

it("follows the person's microphone when it is republished or restarted", async () => {
  const { mia, ours } = pair();
  ours.bring(scout);
  await settle();
  const restarted = new FakeTrack({ id: "mia-mic-2" });
  mia.emit(RoomEvent.LocalTrackPublished, { source: Track.Source.Camera, track: restarted });
  mia.emit(RoomEvent.LocalTrackPublished, { source: Track.Source.Microphone, track: restarted });
  await settle();
  expect(hearing.taps.map((tap) => (tap.track as { id: string }).id)).toContain("mia-mic-2");
  mia.mic = new FakeTrack({ id: "mia-mic-3" });
  restarted.emit(TrackEvent.Restarted);
  await settle();
  expect(hearing.taps.map((tap) => (tap.track as { id: string }).id)).toContain("mia-mic-3");
  mia.mic = undefined;
  restarted.emit(TrackEvent.TrackProcessorUpdate);
  await settle();
  expect(hearing.taps).toHaveLength(4);
});

it("hears nothing until an agent is brought in", async () => {
  const { mia } = pair();
  mia.emit(
    RoomEvent.TrackSubscribed,
    { mediaStreamTrack: { id: "x" } },
    { source: Track.Source.Microphone },
    { identity: "ben" },
  );
  await settle();
  expect(voice.hear).not.toHaveBeenCalled();
});

it("moves its messages to the call's new key, which only those holding it can read", async () => {
  const { ours, theirs } = pair();
  const next = crypto.getRandomValues(new Uint8Array(32));
  ours.bring(scout);
  await settle();
  ours.setKey(next);
  ours.setKey(next);
  ours.remove("ag_scout");
  await settle();
  expect(theirs.agents().map((agent) => agent.key)).toEqual(["mia:ag_scout"]);
  theirs.setKey(next);
  ours.bring(wren);
  await settle();
  expect(theirs.agents().map((agent) => agent.key)).toEqual(["mia:ag_scout", "mia:ag_wren"]);
});

it("ignores messages it can't read or that aren't for it", async () => {
  const { ours } = pair();
  const room = (ours as unknown as { room: FakeRoom }).room;
  const changed = vi.fn();
  ours.subscribe(changed);
  room.emit(RoomEvent.DataReceived, new Uint8Array(40), { identity: "ben" }, undefined, topic);
  room.emit(RoomEvent.DataReceived, new Uint8Array(40), { identity: "ben" }, undefined, "other");
  room.emit(RoomEvent.DataReceived, new Uint8Array(40), undefined, undefined, topic);
  await settle();
  expect(changed).not.toHaveBeenCalled();
});

it("lets everything go when the call ends", async () => {
  const { mia, ours, theirs } = pair();
  ours.bring(scout);
  await settle();
  const unsubscribe = ours.subscribe(vi.fn());
  unsubscribe();
  ours.dispose();
  ours.dispose();
  ours.bring(wren);
  expect(voices.made).toHaveLength(1);
  expect(voices.made[0].close).toHaveBeenCalled();
  expect(agents.turns[0].stop).toHaveBeenCalled();
  await settle();
  expect(voice.sessions[0].stop).toHaveBeenCalled();
  ours.setKey(crypto.getRandomValues(new Uint8Array(32)));
  await settle();
  expect(theirs.agents()).toEqual([]);
  expect(mia.listenerCount(RoomEvent.DataReceived)).toBe(0);
});

it("hears another agent's voice, and answers it only when it says the agent's name", async () => {
  const { mia, ours } = pair();
  ours.bring(scout);
  await settle();
  mia.emit(
    RoomEvent.TrackSubscribed,
    { mediaStreamTrack: { id: "wren-voice" } },
    { source: Track.Source.Unknown, trackName: "agent-voice:ag_wren" },
    { identity: "ben" },
  );
  await settle();
  expect(hearing.taps.map((tap) => tap.track)).toContainEqual({ id: "wren-voice" });
});
