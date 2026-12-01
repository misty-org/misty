import { afterEach, beforeEach, expect, it, vi } from "vitest";

vi.mock("./agent_hearing_worklet.ts?worker&url", () => ({ default: "hearing-worklet.js" }));

import { tapVoice } from "./agent_hearing";

class FakeNode {
  port = { onmessage: null as ((event: { data: ArrayBuffer }) => void) | null };
  connect = vi.fn((next: unknown) => next);
  constructor(
    readonly context: FakeContext,
    readonly name: string,
  ) {
    nodes.push(this);
  }
}

class FakeContext {
  destination = { kind: "destination" };
  audioWorklet = { addModule: vi.fn(() => Promise.resolve()) };
  resume = vi.fn(() => Promise.resolve());
  close = vi.fn(() => Promise.resolve());
  gain = { gain: { value: 1 }, connect: vi.fn((next: unknown) => next) };
  constructor() {
    contexts.push(this);
  }
  createMediaStreamSource() {
    return { connect: vi.fn((next: unknown) => next) };
  }
  createGain() {
    return this.gain;
  }
}

let contexts: FakeContext[] = [];
let nodes: FakeNode[] = [];

beforeEach(() => {
  contexts = [];
  nodes = [];
  vi.stubGlobal("AudioContext", FakeContext);
  vi.stubGlobal("AudioWorkletNode", FakeNode);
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

const track = {} as MediaStreamTrack;

it("hands what it hears on as base64 PCM, silently, until stopped", async () => {
  const heard = vi.fn();
  const stop = await tapVoice(track, heard);
  const context = contexts[0];
  expect(context.audioWorklet.addModule).toHaveBeenCalledWith("hearing-worklet.js");
  expect(nodes[0].name).toBe("misty-agent-hearing");
  expect(context.gain.gain.value).toBe(0);
  expect(context.gain.connect).toHaveBeenCalledWith(context.destination);
  const bytes = new Uint8Array([1, 2, 3, 250]);
  nodes[0].port.onmessage?.({ data: bytes.buffer });
  expect(heard).toHaveBeenCalledWith(btoa(String.fromCharCode(1, 2, 3, 250)));
  stop();
  stop();
  expect(context.close).toHaveBeenCalledTimes(1);
  nodes[0].port.onmessage?.({ data: bytes.buffer });
  expect(heard).toHaveBeenCalledTimes(1);
});

it("closes its audio and passes the failure on when it can't start", async () => {
  vi.stubGlobal(
    "AudioContext",
    class extends FakeContext {
      audioWorklet = { addModule: vi.fn(() => Promise.reject(new Error("blocked"))) };
      close = vi.fn(() => Promise.reject(new Error("already closed")));
    },
  );
  await expect(tapVoice(track, vi.fn())).rejects.toThrow("blocked");
  expect(contexts[0].close).toHaveBeenCalled();
});
