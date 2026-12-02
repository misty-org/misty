import { Track, type Room } from "livekit-client";
import { afterEach, beforeEach, expect, it, vi } from "vitest";

const tauri = vi.hoisted(() => {
  class Channel<T> {
    onmessage: (message: T) => void = () => undefined;
  }
  return { Channel, invoke: vi.fn((..._args: unknown[]) => Promise.resolve()) };
});
vi.mock("@tauri-apps/api/core", () => tauri);
vi.mock("./screen_audio_worklet.ts?worker&url", () => ({ default: "screen-audio-worklet.js" }));

import { shareScreenAudio } from "./screen_audio";

class FakeNode {
  static made: FakeNode[] = [];
  port = { postMessage: vi.fn() };
  connect = vi.fn();
  disconnect = vi.fn();
  constructor(
    readonly context: unknown,
    readonly name: string,
    readonly options: unknown,
  ) {
    FakeNode.made.push(this);
  }
}

const output = { stop: vi.fn() };

class FakeContext {
  static made: FakeContext[] = [];
  addModule = vi.fn((..._args: unknown[]) => Promise.resolve());
  audioWorklet = { addModule: this.addModule };
  resume = vi.fn(() => Promise.resolve());
  close = vi.fn(() => Promise.resolve());
  destination = { channelCount: 0, stream: { getAudioTracks: () => [output] } };
  constructor(readonly options: unknown) {
    FakeContext.made.push(this);
  }
  createMediaStreamDestination() {
    return this.destination;
  }
}

function fakeRoom() {
  const published = { track: { id: "screen-audio" } };
  const local = {
    publishTrack: vi.fn((..._args: unknown[]) => Promise.resolve(published)),
    unpublishTrack: vi.fn((..._args: unknown[]) => Promise.resolve()),
  };
  return { room: { localParticipant: local } as unknown as Room, local, published };
}

const channels = () => {
  const call = tauri.invoke.mock.calls.find(([name]) => name === "voice_share_audio_start");
  return call![1] as {
    audio: { onmessage: (chunk: ArrayBuffer) => void };
    ended: { onmessage: (why: string) => void };
  };
};
const starts = () =>
  tauri.invoke.mock.calls.filter(([name]) => name === "voice_share_audio_start").length;

beforeEach(() => {
  FakeNode.made = [];
  FakeContext.made = [];
  output.stop.mockClear();
  tauri.invoke.mockReset().mockResolvedValue(undefined);
  vi.stubGlobal("AudioContext", FakeContext);
  vi.stubGlobal("AudioWorkletNode", FakeNode);
});

afterEach(() => {
  vi.unstubAllGlobals();
});

it("plays the screen's sound into the call as its own stereo track", async () => {
  const { room, local, published } = fakeRoom();
  const stopped = vi.fn();
  const stop = await shareScreenAudio(room, stopped);
  const context = FakeContext.made[0];
  expect(context.options).toEqual({ sampleRate: 48_000, latencyHint: "interactive" });
  expect(context.addModule).toHaveBeenCalledWith("screen-audio-worklet.js");
  expect(FakeNode.made[0].name).toBe("misty-screen-audio");
  expect(context.destination.channelCount).toBe(2);
  expect(local.publishTrack).toHaveBeenCalledWith(
    output,
    expect.objectContaining({ source: Track.Source.ScreenShareAudio, forceStereo: true }),
  );

  const chunk = new ArrayBuffer(16);
  channels().audio.onmessage(chunk);
  expect(FakeNode.made[0].port.postMessage).toHaveBeenCalledWith(chunk, [chunk]);

  await stop();
  expect(tauri.invoke).toHaveBeenCalledWith("voice_share_audio_stop");
  expect(local.unpublishTrack).toHaveBeenCalledWith(published.track);
  expect(output.stop).toHaveBeenCalled();
  expect(FakeNode.made[0].disconnect).toHaveBeenCalled();
  expect(context.close).toHaveBeenCalled();
  await stop();
  expect(context.close).toHaveBeenCalledTimes(1);
  channels().ended.onmessage("gone");
  expect(starts()).toBe(1);
  expect(stopped).not.toHaveBeenCalled();
});

it("starts the capture again when it ends, and gives up after five tries", async () => {
  const { room } = fakeRoom();
  const stopped = vi.fn();
  await shareScreenAudio(room, stopped);
  for (let tries = 0; tries < 5; tries++) channels().ended.onmessage("ended");
  expect(starts()).toBe(6);
  channels().ended.onmessage("ended");
  await vi.waitFor(() => expect(stopped).toHaveBeenCalledTimes(1));
  expect(FakeContext.made[0].close).toHaveBeenCalled();
});

it("gives up when the capture can't start again", async () => {
  const { room } = fakeRoom();
  const stopped = vi.fn();
  await shareScreenAudio(room, stopped);
  tauri.invoke.mockImplementation((name) =>
    name === "voice_share_audio_start" ? Promise.reject(new Error("denied")) : Promise.resolve(),
  );
  channels().ended.onmessage("ended");
  await vi.waitFor(() => expect(stopped).toHaveBeenCalledTimes(1));
});

it("stops sharing the sound when the window goes away", async () => {
  const { room, local } = fakeRoom();
  await shareScreenAudio(room, vi.fn());
  window.dispatchEvent(new Event("pagehide"));
  await vi.waitFor(() => expect(local.unpublishTrack).toHaveBeenCalled());
  expect(tauri.invoke).toHaveBeenCalledWith("voice_share_audio_stop");
});

it("cleans up and says so when the sound can't be captured", async () => {
  const { room, local } = fakeRoom();
  tauri.invoke.mockImplementation((name) =>
    name === "voice_share_audio_start"
      ? Promise.reject(new Error("no permission"))
      : Promise.resolve(),
  );
  await expect(shareScreenAudio(room, vi.fn())).rejects.toThrow("no permission");
  expect(local.publishTrack).not.toHaveBeenCalled();
  expect(FakeContext.made[0].close).toHaveBeenCalled();
  expect(tauri.invoke).toHaveBeenCalledWith("voice_share_audio_stop");
});

it("takes the track back off when sharing stopped while it was being published", async () => {
  const { room, local, published } = fakeRoom();
  let publish!: (value: typeof published) => void;
  local.publishTrack.mockImplementation(
    () => new Promise<typeof published>((resolve) => (publish = resolve)),
  );
  const sharing = shareScreenAudio(room, vi.fn());
  await vi.waitFor(() => expect(local.publishTrack).toHaveBeenCalled());
  window.dispatchEvent(new Event("pagehide"));
  publish(published);
  await expect(sharing).rejects.toThrow("The screen's sound stopped.");
  expect(local.unpublishTrack).toHaveBeenCalledWith(published.track);
});
