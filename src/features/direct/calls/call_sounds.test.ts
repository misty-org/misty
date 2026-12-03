import { afterEach, beforeAll, expect, it, vi } from "vitest";
import type * as CallSoundsModule from "./call_sounds";

const sink = vi.hoisted(() => ({ wake: vi.fn(), destination: { name: "out" } }));
vi.mock("./speaker_sink", () => ({
  speakerSink: vi.fn(() => ({ destination: sink.destination, wake: sink.wake, close: vi.fn() })),
}));

const made = vi.hoisted(() => ({
  oscillators: [] as {
    frequency: { value: number };
    start: ReturnType<typeof vi.fn>;
    stop: ReturnType<typeof vi.fn>;
    connect: ReturnType<typeof vi.fn>;
  }[],
  contexts: 0,
}));

class FakeContext {
  currentTime = 10;
  constructor() {
    made.contexts += 1;
  }
  createOscillator() {
    const gainParam = {
      setValueAtTime: vi.fn(),
      linearRampToValueAtTime: vi.fn(),
      exponentialRampToValueAtTime: vi.fn(),
    };
    const gain = { gain: gainParam, connect: vi.fn(() => gain) };
    const oscillator = {
      type: "",
      frequency: { value: 0 },
      connect: vi.fn(() => gain),
      start: vi.fn(),
      stop: vi.fn(),
    };
    made.oscillators.push(oscillator);
    return oscillator;
  }
  createGain() {
    const gain = {
      gain: {
        setValueAtTime: vi.fn(),
        linearRampToValueAtTime: vi.fn(),
        exponentialRampToValueAtTime: vi.fn(),
      },
      connect: vi.fn((to: unknown) => to),
    };
    return gain;
  }
}

let sounds: typeof CallSoundsModule;

beforeAll(async () => {
  vi.stubGlobal("AudioContext", FakeContext);
  sounds = await import("./call_sounds");
});

afterEach(() => {
  made.oscillators.length = 0;
  vi.useRealTimers();
});

it("plays each note of a sound on one shared audio context", () => {
  sounds.playCallSound("join");
  sounds.playCallSound("mute");
  expect(made.contexts).toBe(1);
  expect(made.oscillators.map((o) => o.frequency.value)).toEqual([523.25, 659.25, 783.99, 392]);
  expect(made.oscillators[0].start).toHaveBeenCalledWith(10.01);
  expect(sink.wake).toHaveBeenCalledTimes(2);
});

it("loops a ring until it is stopped", () => {
  vi.useFakeTimers();
  const stop = sounds.loopCallSound("ring");
  expect(made.oscillators).toHaveLength(4);
  vi.advanceTimersByTime(2_500);
  expect(made.oscillators).toHaveLength(8);
  stop();
  vi.advanceTimersByTime(10_000);
  expect(made.oscillators).toHaveLength(8);
});

it("loops a ringback more slowly", () => {
  vi.useFakeTimers();
  const stop = sounds.loopCallSound("ringback");
  vi.advanceTimersByTime(2_999);
  expect(made.oscillators).toHaveLength(1);
  vi.advanceTimersByTime(1);
  expect(made.oscillators).toHaveLength(2);
  stop();
});
