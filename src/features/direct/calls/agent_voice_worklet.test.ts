import { beforeAll, expect, it, vi } from "vitest";

interface Port {
  onmessage: ((event: { data: unknown }) => void) | null;
  postMessage: ReturnType<typeof vi.fn>;
}

interface Processor {
  port: Port;
  process(inputs: Float32Array[][], outputs: Float32Array[][]): boolean;
}

let Made: new () => Processor;

beforeAll(async () => {
  const scope = globalThis as Record<string, unknown>;
  scope.AudioWorkletProcessor = class {
    port: Port = { onmessage: null, postMessage: vi.fn() };
  };
  scope.registerProcessor = (name: string, processor: new () => Processor) => {
    if (name === "misty-agent-voice") Made = processor;
  };
  await import("./agent_voice_worklet");
});

const chunk = (...values: number[]) => new Int16Array(values).buffer;

it("plays queued speech across frames, then says it is idle once", () => {
  const voice = new Made();
  voice.port.onmessage?.({ data: chunk(16384, -16384, 32767) });
  const first = new Float32Array(2);
  expect(voice.process([], [[first]])).toBe(true);
  expect([...first]).toEqual([0.5, -0.5]);
  expect(voice.port.postMessage).not.toHaveBeenCalled();
  const second = new Float32Array(3);
  voice.process([], [[second]]);
  expect(second[0]).toBeCloseTo(32767 / 32768);
  expect([second[1], second[2]]).toEqual([0, 0]);
  expect(voice.port.postMessage).toHaveBeenCalledWith("idle");
  voice.process([], [[new Float32Array(2)]]);
  expect(voice.port.postMessage).toHaveBeenCalledTimes(1);
});

it("plays silence with nothing queued and keeps running without an output", () => {
  const voice = new Made();
  const out = new Float32Array([1, 1]);
  voice.process([], [[out]]);
  expect([...out]).toEqual([0, 0]);
  expect(voice.process([], [])).toBe(true);
  expect(voice.port.postMessage).not.toHaveBeenCalled();
});

it("drops what is queued when hushed, telling the page only while it was playing", () => {
  const voice = new Made();
  voice.port.onmessage?.({ data: { clear: true } });
  expect(voice.port.postMessage).not.toHaveBeenCalled();
  voice.port.onmessage?.({ data: chunk(1000, 1000, 1000) });
  voice.port.onmessage?.({ data: { clear: true } });
  expect(voice.port.postMessage).toHaveBeenCalledWith("idle");
  const out = new Float32Array(3);
  voice.process([], [[out]]);
  expect([...out]).toEqual([0, 0, 0]);
  expect(voice.port.postMessage).toHaveBeenCalledTimes(1);
});
