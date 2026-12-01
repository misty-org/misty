import { afterEach, beforeEach, expect, it, vi } from "vitest";

const suppressor = vi.hoisted(() => {
  const nodes: { disconnect: ReturnType<typeof vi.fn>; destroy: ReturnType<typeof vi.fn> }[] = [];
  return {
    nodes,
    loadRnnoise: vi.fn(() => Promise.resolve(new ArrayBuffer(8))),
    RnnoiseWorkletNode: vi.fn(function (
      this: Record<string, unknown>,
      context: unknown,
      options: unknown,
    ) {
      this.context = context;
      this.options = options;
      this.connect = vi.fn((next: unknown) => next);
      this.disconnect = vi.fn();
      this.destroy = vi.fn();
      nodes.push(this as never);
    }),
  };
});
vi.mock("@sapphi-red/web-noise-suppressor", () => suppressor);

class FakeContext {
  static made: FakeContext[] = [];
  state = "running";
  options: unknown;
  addModule = vi.fn(() => Promise.resolve());
  audioWorklet = { addModule: this.addModule };
  resume = vi.fn(() => Promise.resolve());
  sources: { connect: ReturnType<typeof vi.fn>; disconnect: ReturnType<typeof vi.fn> }[] = [];
  outputs: { stop: ReturnType<typeof vi.fn> }[] = [];
  constructor(options: unknown) {
    this.options = options;
    FakeContext.made.push(this);
  }
  createMediaStreamSource() {
    const source = { connect: vi.fn((next: unknown) => next), disconnect: vi.fn() };
    this.sources.push(source);
    return source;
  }
  createMediaStreamDestination() {
    const output = { stop: vi.fn() };
    this.outputs.push(output);
    return { stream: { getAudioTracks: () => [output] } };
  }
}

interface Processor {
  name: string;
  processedTrack?: unknown;
  init(options: { track: unknown; audioContext: FakeContext }): Promise<void>;
  restart(options: { track: unknown; audioContext: FakeContext }): Promise<void>;
  destroy(): Promise<void>;
}

function fakeTrack(running?: string) {
  const track = {
    processor: running ? { name: running } : undefined,
    context: undefined as unknown,
    getProcessor: () => track.processor,
    stopProcessor: vi.fn(() => Promise.resolve()),
    setAudioContext: vi.fn((context: unknown) => {
      track.context = context;
    }),
    setProcessor: vi.fn((processor: Processor) => {
      track.processor = processor;
      return Promise.resolve();
    }),
  };
  return track;
}

async function load() {
  return (await import("./noise_reduction")).applyNoiseReduction;
}

beforeEach(() => {
  vi.resetModules();
  FakeContext.made = [];
  suppressor.nodes.length = 0;
  suppressor.loadRnnoise.mockClear();
  suppressor.RnnoiseWorkletNode.mockClear();
  vi.stubGlobal("AudioContext", FakeContext);
  vi.stubGlobal(
    "MediaStream",
    class {
      constructor(readonly tracks: unknown[]) {}
    },
  );
});

afterEach(() => {
  vi.unstubAllGlobals();
});

it("leaves the microphone alone when noise reduction is already as asked", async () => {
  const apply = await load();
  const off = fakeTrack();
  await apply(off as never, false);
  const on = fakeTrack("misty-noise-reduction");
  await apply(on as never, true);
  expect(off.setProcessor).not.toHaveBeenCalled();
  expect(off.stopProcessor).not.toHaveBeenCalled();
  expect(on.setProcessor).not.toHaveBeenCalled();
  expect(on.stopProcessor).not.toHaveBeenCalled();
});

it("turns noise reduction off by stopping the microphone's processor", async () => {
  const apply = await load();
  const track = fakeTrack("misty-noise-reduction");
  await apply(track as never, false);
  expect(track.stopProcessor).toHaveBeenCalledTimes(1);
});

it("runs the microphone through the noise suppressor on one shared 48 kHz context", async () => {
  const apply = await load();
  const track = fakeTrack("someone-else");
  await apply(track as never, true);
  expect(track.setAudioContext).toHaveBeenCalledTimes(1);
  expect(FakeContext.made).toHaveLength(1);
  expect(FakeContext.made[0].options).toEqual({ sampleRate: 48_000 });
  const processor = track.processor as unknown as Processor;
  expect(processor.name).toBe("misty-noise-reduction");

  const context = FakeContext.made[0];
  const mic = { id: "mic" };
  await processor.init({ track: mic, audioContext: context });
  expect(context.addModule).toHaveBeenCalledTimes(1);
  expect(suppressor.loadRnnoise).toHaveBeenCalledTimes(1);
  expect(suppressor.RnnoiseWorkletNode).toHaveBeenCalledWith(context, {
    maxChannels: 1,
    wasmBinary: expect.any(ArrayBuffer),
  });
  expect(context.sources[0].connect).toHaveBeenCalledWith(suppressor.nodes[0]);
  expect(context.resume).toHaveBeenCalled();
  expect(processor.processedTrack).toBe(context.outputs[0]);

  await processor.restart({ track: mic, audioContext: context });
  expect(context.sources[0].disconnect).toHaveBeenCalled();
  expect(suppressor.nodes[0].destroy).toHaveBeenCalled();
  expect(context.outputs[0].stop).toHaveBeenCalled();
  expect(processor.processedTrack).toBe(context.outputs[1]);
  expect(context.addModule).toHaveBeenCalledTimes(1);
  expect(suppressor.loadRnnoise).toHaveBeenCalledTimes(1);

  await processor.destroy();
  await processor.destroy();
  expect(processor.processedTrack).toBeUndefined();

  const second = fakeTrack();
  await apply(second as never, true);
  expect(second.context).toBe(context);
});

it("makes a new context once the last one closed", async () => {
  const apply = await load();
  await apply(fakeTrack() as never, true);
  FakeContext.made[0].state = "closed";
  await apply(fakeTrack() as never, true);
  expect(FakeContext.made).toHaveLength(2);
});

it("tries loading the suppressor and its worklet again after a failure", async () => {
  const apply = await load();
  const track = fakeTrack();
  await apply(track as never, true);
  const processor = track.processor as unknown as Processor;
  const context = FakeContext.made[0];

  suppressor.loadRnnoise.mockRejectedValueOnce(new Error("no wasm"));
  await expect(processor.init({ track: {}, audioContext: context })).rejects.toThrow("no wasm");
  await processor.init({ track: {}, audioContext: context });
  expect(suppressor.loadRnnoise).toHaveBeenCalledTimes(2);

  const fresh = new FakeContext({});
  fresh.addModule.mockRejectedValueOnce(new Error("no worklet"));
  await expect(processor.init({ track: {}, audioContext: fresh })).rejects.toThrow("no worklet");
  await processor.init({ track: {}, audioContext: fresh });
  expect(fresh.addModule).toHaveBeenCalledTimes(2);
});
