import { afterEach, beforeEach, expect, it, vi } from "vitest";
import type * as CallSounds from "./call_sounds";

let playCallSound: typeof CallSounds.playCallSound;
let previewSound: typeof CallSounds.previewSound;

const sink = vi.hoisted(() => ({ wake: vi.fn(), destination: { name: "out" } }));
vi.mock("./speaker_sink", () => ({ speakerSink: () => sink }));

const fetchSample = vi.fn(async (_url: string) => new Response(new Uint8Array([1])));
const decode = vi.fn(async (bytes: ArrayBuffer) => ({ bytes }));
const createSource = vi.fn(() => ({
  buffer: null,
  connect: vi.fn(),
  start: vi.fn(),
  stop: vi.fn(),
  onended: null as (() => void) | null,
}));
const opened = vi.fn();
class FakeContext {
  constructor() {
    opened();
  }
  decodeAudioData = decode;
  createBufferSource = createSource;
}

beforeEach(async () => {
  vi.resetModules();
  ({ playCallSound, previewSound } = await import("./call_sounds"));
  vi.stubGlobal("AudioContext", FakeContext);
  vi.stubGlobal("fetch", fetchSample);
});

afterEach(() => {
  vi.unstubAllGlobals();
  vi.clearAllMocks();
});

it("routes call and message sounds through the saved speaker and caches the message clip", async () => {
  const cues = [
    "join",
    "leave",
    "personJoined",
    "personLeft",
    "mute",
    "unmute",
    "message",
  ] as const;
  for (const sound of cues) playCallSound(sound);
  playCallSound("message");
  await vi.waitFor(() => expect(createSource).toHaveBeenCalledTimes(8));
  expect(fetchSample.mock.calls.map(([url]) => url.split("/").pop())).toEqual([
    "join.mp3",
    "leave.mp3",
    "person_joined.mp3",
    "person_left.mp3",
    "mute.mp3",
    "unmute.mp3",
    "message.mp3",
  ]);
  expect(decode).toHaveBeenCalledTimes(7);
  expect(opened).toHaveBeenCalledTimes(1);
  expect(sink.wake).toHaveBeenCalledTimes(8);
  for (const source of createSource.mock.results) {
    expect(source.value.buffer).not.toBeNull();
    expect(source.value.connect).toHaveBeenCalledWith(sink.destination);
    expect(source.value.start).toHaveBeenCalledOnce();
  }
});

it.each([
  ["agentFinished", "warm_keys_falling.mp3"],
  ["agentNeedsInput", "warm_keys_rising.mp3"],
] as const)(
  "previews the host's %s clip and waits for playback to finish",
  async (id, filename) => {
    const controller = new AbortController();
    const done = previewSound(id, controller.signal);
    await vi.waitFor(() => expect(createSource).toHaveBeenCalledOnce());
    expect(fetchSample.mock.calls[0][0]).toMatch(new RegExp(filename + "$"));
    const source = createSource.mock.results[0].value;
    expect(source.connect).toHaveBeenCalledWith(sink.destination);
    expect(source.start).toHaveBeenCalledOnce();
    controller.abort();
    expect(source.stop).toHaveBeenCalledOnce();
    source.onended();
    await done;
  },
);

it("skips disabled call cues before loading but still allows their previews", async () => {
  const { useSoundPreferences } = await import("@/shared/lib/sound_preferences");
  useSoundPreferences.setState(({ value }) => ({ value: { ...value, mute: false } }));
  playCallSound("mute");
  expect(opened).not.toHaveBeenCalled();
  playCallSound("unmute");
  await vi.waitFor(() => expect(createSource).toHaveBeenCalledOnce());
  expect(fetchSample.mock.calls[0][0]).toMatch(/unmute\.mp3$/);
  const done = previewSound("mute", new AbortController().signal);
  await vi.waitFor(() => expect(createSource).toHaveBeenCalledTimes(2));
  createSource.mock.results[1].value.onended();
  await done;
});

it("drops a cancelled preview while decoding without silencing a real alert", async () => {
  const controller = new AbortController();
  const done = previewSound("message", controller.signal);
  controller.abort();
  await done;
  expect(createSource).not.toHaveBeenCalled();
  playCallSound("message");
  await vi.waitFor(() => expect(createSource).toHaveBeenCalledOnce());
  expect(decode).toHaveBeenCalledOnce();
});

it("retries a sample on the next request if decoding fails", async () => {
  decode.mockRejectedValueOnce(new Error("Decode failed"));
  playCallSound("unmute");
  await vi.waitFor(() => expect(decode).toHaveBeenCalledOnce());
  expect(createSource).not.toHaveBeenCalled();
  playCallSound("unmute");
  await vi.waitFor(() => expect(createSource).toHaveBeenCalledOnce());
  expect(decode).toHaveBeenCalledTimes(2);
});
