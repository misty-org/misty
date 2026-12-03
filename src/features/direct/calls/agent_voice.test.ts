import { afterEach, beforeEach, expect, it, vi } from "vitest";

vi.mock("./agent_voice_worklet.ts?worker&url", () => ({ default: "voice-worklet.js" }));
vi.mock("./use_live_kit_call", () => ({ AGENT_VOICE_PREFIX: "agent-voice:" }));
const sink = vi.hoisted(() => ({
  close: vi.fn(),
  speakerSink: vi.fn(),
}));
vi.mock("./speaker_sink", () => ({
  speakerSink: (...args: unknown[]) => {
    sink.speakerSink(...args);
    return { destination: { kind: "speaker" }, wake: vi.fn(), close: sink.close };
  },
}));

import type { Room } from "livekit-client";
import { AgentVoice } from "./agent_voice";

class FakeNode {
  port = { onmessage: null as ((event: { data: unknown }) => void) | null, postMessage: vi.fn() };
  connect = vi.fn();
  disconnect = vi.fn();
  constructor(
    readonly context: FakeContext,
    readonly name: string,
    readonly options: unknown,
  ) {
    nodes.push(this);
  }
}

const track = { stop: vi.fn(), kind: "audio" };

class FakeContext {
  audioWorklet = { addModule: vi.fn(() => Promise.resolve()) };
  gains: {
    gain: { value: number };
    connect: ReturnType<typeof vi.fn>;
    disconnect: ReturnType<typeof vi.fn>;
  }[] = [];
  resume = vi.fn(() => Promise.resolve());
  close = vi.fn(() => Promise.resolve());
  constructor(readonly options: unknown) {
    contexts.push(this);
  }
  createMediaStreamDestination() {
    return { channelCount: 2, stream: { getAudioTracks: () => [track] } };
  }
  createGain() {
    const gain = { gain: { value: -1 }, connect: vi.fn(), disconnect: vi.fn() };
    this.gains.push(gain);
    return gain;
  }
}

let contexts: FakeContext[] = [];
let nodes: FakeNode[] = [];

const publication = { track: { id: "published" } };

function fakeRoom() {
  return {
    localParticipant: {
      publishTrack: vi.fn(() => Promise.resolve(publication)),
      unpublishTrack: vi.fn(() => Promise.resolve()),
    },
  };
}

beforeEach(() => {
  contexts = [];
  nodes = [];
  track.stop.mockClear();
  sink.close.mockClear();
  vi.stubGlobal("AudioContext", FakeContext);
  vi.stubGlobal("AudioWorkletNode", FakeNode);
});

afterEach(() => {
  vi.unstubAllGlobals();
});

const pcmOf = (...values: number[]) =>
  btoa(String.fromCharCode(...new Uint8Array(new Int16Array(values).buffer)));

it("publishes the agent's voice into the call as its own named track, once", async () => {
  const room = fakeRoom();
  const voice = new AgentVoice(room as unknown as Room, "ada", vi.fn());
  const opening = voice.open();
  expect(voice.open()).toBe(opening);
  await opening;
  expect(contexts).toHaveLength(1);
  expect(contexts[0].audioWorklet.addModule).toHaveBeenCalledWith("voice-worklet.js");
  expect(nodes[0].name).toBe("misty-agent-voice");
  expect(room.localParticipant.publishTrack).toHaveBeenCalledWith(
    track,
    expect.objectContaining({ name: "agent-voice:ada", dtx: false, red: false }),
  );
  expect(contexts[0].gains[0].gain.value).toBe(1);
});

it("plays speech resampled to its own rate and tells when it has finished", async () => {
  const idle = vi.fn();
  const voice = new AgentVoice(null, "ada", idle);
  await voice.speak(pcmOf(100, 200, 300, 400), 48_000);
  const node = nodes[0];
  const [buffer, transfer] = node.port.postMessage.mock.calls[0] as [ArrayBuffer, ArrayBuffer[]];
  expect(transfer).toEqual([buffer]);
  expect([...new Int16Array(buffer)]).toEqual([100, 300]);
  await voice.speak(pcmOf(7, 8), 24_000);
  expect([...new Int16Array(node.port.postMessage.mock.calls[1][0] as ArrayBuffer)]).toEqual([
    7, 8,
  ]);
  await voice.speak(pcmOf(5), 0);
  expect([...new Int16Array(node.port.postMessage.mock.calls[2][0] as ArrayBuffer)]).toEqual([5]);
  node.port.onmessage?.({ data: "idle" });
  node.port.onmessage?.({ data: "other" });
  expect(idle).toHaveBeenCalledTimes(1);
});

it("hushes the voice and silences it locally while deafened", async () => {
  const voice = new AgentVoice(null, "ada", vi.fn());
  voice.deafen(true);
  voice.hush();
  await voice.open();
  const heard = contexts[0].gains[0];
  expect(heard.gain.value).toBe(0);
  voice.deafen(false);
  expect(heard.gain.value).toBe(1);
  voice.hush();
  expect(nodes[0].port.postMessage).toHaveBeenCalledWith({ clear: true });
});

it("takes its track out of the call and lets everything go when closed", async () => {
  const room = fakeRoom();
  const idle = vi.fn();
  const voice = new AgentVoice(room as unknown as Room, "ada", idle);
  await voice.open();
  await voice.close();
  await voice.close();
  expect(room.localParticipant.unpublishTrack).toHaveBeenCalledTimes(1);
  expect(room.localParticipant.unpublishTrack).toHaveBeenCalledWith(publication.track);
  expect(track.stop).toHaveBeenCalled();
  expect(nodes[0].disconnect).toHaveBeenCalled();
  expect(sink.close).toHaveBeenCalled();
  expect(contexts[0].close).toHaveBeenCalled();
  nodes[0].port.onmessage?.({ data: "idle" });
  expect(idle).not.toHaveBeenCalled();
  await voice.speak(pcmOf(1), 24_000);
  expect(nodes[0].port.postMessage).not.toHaveBeenCalled();
});

it("unpublishes a track that arrives after the voice was closed", async () => {
  const room = fakeRoom();
  let publish!: (value: typeof publication) => void;
  room.localParticipant.publishTrack.mockReturnValue(new Promise((resolve) => (publish = resolve)));
  const voice = new AgentVoice(room as unknown as Room, "ada", vi.fn());
  const opening = voice.open();
  await vi.waitFor(() => expect(room.localParticipant.publishTrack).toHaveBeenCalled());
  const closing = voice.close();
  publish(publication);
  await opening;
  await closing;
  expect(room.localParticipant.unpublishTrack).toHaveBeenCalledWith(publication.track);
});

it("closes cleanly when it never opened or its worklet failed", async () => {
  await new AgentVoice(null, "ada", vi.fn()).close();
  vi.stubGlobal(
    "AudioContext",
    class extends FakeContext {
      audioWorklet = { addModule: vi.fn(() => Promise.reject(new Error("no worklet"))) };
    },
  );
  const voice = new AgentVoice(null, "ada", vi.fn());
  await expect(voice.open()).rejects.toThrow("no worklet");
  await voice.close();
  expect(contexts[0].close).toHaveBeenCalled();
});
