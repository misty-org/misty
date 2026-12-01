import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

const host = vi.hoisted(() => ({
  said: [] as string[],
  written: [] as [string, unknown][],
  values: {} as Record<string, unknown>,
}));

vi.mock("@/features/settings/preference_access", () => ({
  useDevicePreferences: { getState: () => ({ state: { values: host.values } }) },
  effectiveValues: (state: { values: Record<string, unknown> }) => state.values,
  writeDevicePreference: vi.fn(async (key: string, value: unknown) => {
    host.written.push([key, value]);
  }),
}));
vi.mock("@/features/voice", () => ({
  say: vi.fn(async (line: string) => {
    host.said.push(line);
  }),
}));

import { TutorTour } from "./tutor_tour";

const tips: (string | undefined)[] = [];
const session = { setTip: (tip: string | undefined) => tips.push(tip) };
const turn = (patch: Partial<{ prompt: string; reply: string; trail: boolean }> = {}) => ({
  prompt: "hello",
  reply: "Hi!",
  trail: false,
  ...patch,
});

beforeEach(() => {
  host.said = [];
  host.written = [];
  host.values = {};
  tips.length = 0;
  vi.spyOn(navigator, "platform", "get").mockReturnValue("MacIntel");
});
afterEach(() => {
  vi.useRealTimers();
});

describe("TutorTour", () => {
  it("walks through every step as each is done, then says goodbye", () => {
    vi.useFakeTimers();
    const tour = new TutorTour(session as never);
    expect(tour.running).toBe(false);
    tour.start();
    expect(host.written).toEqual([["agents.companion.toured", true]]);
    expect(tour.running).toBe(true);
    expect(tips.at(-1)).toBe("Hi, I'm Misty. Hold control and option anywhere and say hello.");
    tour.answered(turn());
    expect(tips.at(-1)).toMatch(/I explain by drawing/);
    tour.answered(turn({ reply: "no drawing" }));
    expect(tips.at(-1)).toMatch(/I explain by drawing/);
    tour.answered(turn({ reply: "```misty-sketch\n{}\n```" }));
    expect(tips.at(-1)).toMatch(/circle something/);
    tour.answered(turn({ trail: true }));
    expect(tips.at(-1)).toMatch(/hold fn, and say a sentence/);
    tour.answered(turn());
    expect(tips.at(-1)).toMatch(/hold fn/);
    tour.dictated();
    expect(tips.at(-1)).toMatch(/^Last one/);
    tour.answered(turn({ reply: "Click File. [GUIDE:1/3]" }));
    expect(tips.at(-1)).toBe("That's it. Hold control and option any time, and ask me anything.");
    expect(tour.running).toBe(false);
    expect(host.said).toHaveLength(6);
    vi.advanceTimersByTime(8_000);
    expect(tips.at(-1)).toBeUndefined();
  });

  it("skips the tour when asked", () => {
    const tour = new TutorTour(session as never);
    tour.start(1);
    tour.answered(turn({ prompt: "please skip the tour" }));
    expect(tips.at(-1)).toBe("Okay, tour skipped.");
    expect(tour.running).toBe(false);
    tour.answered(turn());
    expect(tips.at(-1)).toBe("Okay, tour skipped.");
  });

  it("names the person's own dictation shortcut, and leaves the step out when dictation is off", () => {
    vi.spyOn(navigator, "platform", "get").mockReturnValue("Win32");
    host.values = { "voice.dictation.shortcut": "Ctrl+Shift+D" };
    const tour = new TutorTour(session as never);
    tour.start(3);
    expect(tips.at(-1)).toBe(
      "You can type with your voice too. Click into any text box, hold ctrl and shift and d, and say a sentence.",
    );
    host.values = { "voice.dictation.enabled": false };
    tour.start(2);
    tour.answered(turn({ trail: true }));
    expect(tips.at(-1)).toMatch(/^Last one/);
    tour.dictated();
    expect(tips.at(-1)).toMatch(/^Last one/);
  });

  it("stops at once, and a step past the end stops it", () => {
    const tour = new TutorTour(session as never);
    tour.start();
    tour.stop();
    expect(tour.running).toBe(false);
    expect(tips.at(-1)).toBeUndefined();
    tour.start(99);
    expect(tour.running).toBe(false);
  });

  it("keeps a new tour's tip when the old goodbye times out", () => {
    vi.useFakeTimers();
    const tour = new TutorTour(session as never);
    tour.start();
    tour.answered(turn({ prompt: "skip" }));
    tour.start();
    vi.advanceTimersByTime(8_000);
    expect(tips.at(-1)).toMatch(/^Hi, I'm Misty/);
  });
});
