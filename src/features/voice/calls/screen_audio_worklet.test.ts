import { beforeAll, expect, it } from "vitest";

interface Processor {
  port: { onmessage: (event: { data: ArrayBuffer }) => void };
  process(inputs: Float32Array[][], outputs: Float32Array[][]): boolean;
}

const registered = new Map<string, new () => Processor>();

beforeAll(async () => {
  Object.assign(globalThis, {
    sampleRate: 1000,
    AudioWorkletProcessor: class {
      port = { onmessage: (_event: unknown) => undefined };
    },
    registerProcessor: (name: string, processor: new () => Processor) =>
      registered.set(name, processor),
  });
  await import("./screen_audio_worklet");
});

const make = () => new (registered.get("misty-screen-audio")!)();

const chunk = (frames: number, start = 0) => {
  const samples = new Int16Array(frames * 2);
  for (let frame = 0; frame < frames; frame++) {
    samples[frame * 2] = (start + frame) * 2;
    samples[frame * 2 + 1] = -(start + frame) * 2;
  }
  return samples.buffer;
};

const play = (processor: Processor, frames: number, stereo = true) => {
  const left = new Float32Array(frames);
  const right = new Float32Array(frames);
  processor.process([], [stereo ? [left, right] : [left]]);
  return { left, right };
};

it("registers itself for the screen's sound", () => {
  expect(registered.has("misty-screen-audio")).toBe(true);
});

it("waits for a little sound before it starts playing, then plays it in order", () => {
  const processor = make();
  processor.port.onmessage({ data: chunk(40) });
  expect(play(processor, 4).left).toEqual(new Float32Array(4));
  processor.port.onmessage({ data: chunk(40, 40) });
  const { left, right } = play(processor, 4);
  expect([...left]).toEqual([0, 2, 4, 6].map((value) => value / 32768));
  expect([...right]).toEqual([0, -2, -4, -6].map((value) => value / 32768));
});

it("plays across chunks and stops to wait again when it runs dry", () => {
  const processor = make();
  processor.port.onmessage({ data: chunk(30) });
  processor.port.onmessage({ data: chunk(30, 30) });
  const first = play(processor, 64);
  expect(first.left[29]).toBeCloseTo(58 / 32768);
  expect(first.left[30]).toBeCloseTo(60 / 32768);
  expect(first.left[60]).toBe(0);
  processor.port.onmessage({ data: chunk(10, 60) });
  expect(play(processor, 4).left).toEqual(new Float32Array(4));
});

it("plays a mono output from the left channel", () => {
  const processor = make();
  processor.port.onmessage({ data: chunk(70) });
  expect(play(processor, 2, false).left[1]).toBeCloseTo(2 / 32768);
});

it("drops the oldest sound once too much has queued, keeping the delay short", () => {
  const processor = make();
  processor.port.onmessage({ data: chunk(200) });
  processor.port.onmessage({ data: chunk(100, 200) });
  const { left } = play(processor, 1);
  expect(left[0]).toBeCloseTo((240 * 2) / 32768);
  processor.port.onmessage({ data: chunk(300, 300) });
  expect(play(processor, 1).left[0]).toBeCloseTo((540 * 2) / 32768);
});

it("keeps running when there is nowhere to play", () => {
  const processor = make();
  expect(processor.process([], [[]])).toBe(true);
});
