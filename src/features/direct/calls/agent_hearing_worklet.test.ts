import { beforeAll, expect, it, vi } from "vitest";

interface Port {
  postMessage: ReturnType<typeof vi.fn>;
}

interface Processor {
  port: Port;
  process(inputs: Float32Array[][]): boolean;
}

let Made: new () => Processor;

beforeAll(async () => {
  const scope = globalThis as Record<string, unknown>;
  scope.sampleRate = 32_000;
  scope.AudioWorkletProcessor = class {
    port: Port = { postMessage: vi.fn() };
  };
  scope.registerProcessor = (name: string, processor: new () => Processor) => {
    if (name === "misty-agent-hearing") Made = processor;
  };
  await import("./agent_hearing_worklet");
});

it("averages the input down to 16 kHz and sends a tenth of a second at a time", () => {
  const hearing = new Made();
  const input = new Float32Array(3200);
  for (let index = 0; index < input.length; index += 2) {
    input[index] = 0.5;
    input[index + 1] = 0.5;
  }
  input[0] = 2;
  input[1] = 2;
  input[2] = -3;
  input[3] = -3;
  expect(hearing.process([[input.subarray(0, 3198)]])).toBe(true);
  expect(hearing.port.postMessage).not.toHaveBeenCalled();
  hearing.process([[input.subarray(3198)]]);
  expect(hearing.port.postMessage).toHaveBeenCalledTimes(1);
  const [buffer, transfer] = hearing.port.postMessage.mock.calls[0] as [ArrayBuffer, ArrayBuffer[]];
  expect(transfer).toEqual([buffer]);
  const samples = new Int16Array(buffer);
  expect(samples.length).toBe(1600);
  expect(samples[0]).toBe(0x7fff);
  expect(samples[1]).toBe(-0x8000);
  expect(samples[2]).toBe(Math.trunc(0.5 * 0x7fff));
});

it("keeps running while no input arrives", () => {
  const hearing = new Made();
  expect(hearing.process([])).toBe(true);
  expect(hearing.process([[]])).toBe(true);
  expect(hearing.port.postMessage).not.toHaveBeenCalled();
});
