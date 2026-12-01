import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

const host = vi.hoisted(() => {
  const listeners = new Map<string, Set<(event: { payload: unknown }) => void>>();
  const commands: Record<string, (args?: Record<string, unknown>) => unknown> = {};
  return {
    listeners,
    commands,
    pills: [] as Record<string, unknown>[],
    emit(name: string, payload: unknown) {
      for (const listener of listeners.get(name) ?? []) listener({ payload });
    },
  };
});

vi.mock("@tauri-apps/api/core", () => ({
  invoke: vi.fn(async (command: string, args?: Record<string, unknown>) => {
    const handler = host.commands[command];
    return handler ? handler(args) : undefined;
  }),
}));
vi.mock("@tauri-apps/api/event", () => ({
  listen: vi.fn(async (name: string, listener: (event: { payload: unknown }) => void) => {
    const set = host.listeners.get(name) ?? new Set();
    set.add(listener);
    host.listeners.set(name, set);
    return () => set.delete(listener);
  }),
  emitTo: vi.fn(async (_target: string, _name: string, payload: Record<string, unknown>) => {
    host.pills.push(payload);
  }),
}));
vi.mock("./speech", () => ({ hear: vi.fn() }));

import { invoke } from "@tauri-apps/api/core";
import { voiceCleanup } from "./api";
import { DictationController } from "./dictation_engine";
import { hear, type HearingEvent, type HearingSession } from "./speech";
import { voiceSettings, type VoiceSettings } from "./voice_settings";
import { vocativeRouting } from "./vocative_route";

const invoked = vi.mocked(invoke);
const routing = { findVocative: vi.fn(), routeToAgent: vi.fn() };
const cleanup = vi.fn();
let heardBy: (event: HearingEvent) => void;
let session: { [K in keyof HearingSession]: ReturnType<typeof vi.fn> };

function calls(command: string) {
  return invoked.mock.calls.filter(([name]) => name === command).map(([, args]) => args);
}

const pill = () => host.pills.at(-1) ?? {};
const settle = () => new Promise((resolve) => setTimeout(resolve, 0));

function settings(more: Partial<VoiceSettings> = {}): VoiceSettings {
  return { ...voiceSettings(undefined), ...more };
}

async function started(more: Partial<VoiceSettings> = {}) {
  const controller = new DictationController(settings(more));
  await controller.start();
  return controller;
}

async function dictate(turn: number, said: string[]) {
  host.emit("misty://dictation", { turn, phase: "start" });
  await settle();
  for (const text of said)
    heardBy({ kind: "heard", input: "mic", text, start: 0, end: 0, words: [] });
  host.emit("misty://dictation", { turn, phase: "finish" });
  await settle();
  await settle();
}

beforeEach(() => {
  host.listeners.clear();
  host.pills.length = 0;
  invoked.mockClear();
  for (const key of Object.keys(host.commands)) delete host.commands[key];
  host.commands.voice_dictation_insert = () => ({ inserted: "typed" });
  routing.findVocative.mockReset().mockReturnValue(null);
  routing.routeToAgent.mockReset();
  vocativeRouting.provide(routing);
  cleanup.mockReset().mockImplementation(async (body: { text: string }) => ({
    text: `${body.text}.`,
  }));
  voiceCleanup.provide(cleanup);
  session = {
    mic: vi.fn(),
    push: vi.fn(),
    reset: vi.fn(),
    remove: vi.fn(),
    stop: vi.fn(async () => undefined),
  };
  vi.mocked(hear)
    .mockReset()
    .mockImplementation(async (onEvent) => {
      heardBy = onEvent;
      return session as unknown as HearingSession;
    });
});

afterEach(() => {
  vi.useRealTimers();
});

describe("dictation", () => {
  it("turns dictation on with its shortcut and off when disposed", async () => {
    const controller = await started({ shortcut: "RightOption", handsFree: false });
    expect(calls("voice_dictation_configure")).toEqual([
      { enabled: true, chord: "RightOption", handsFree: false },
    ]);
    await controller.configure(settings({ dictation: false }));
    expect(calls("voice_dictation_configure").at(-1)).toEqual({
      enabled: false,
      chord: null,
      handsFree: true,
    });
    controller.dispose();
    await settle();
    expect(calls("voice_dictation_configure").at(-1)).toEqual({
      enabled: false,
      chord: null,
      handsFree: false,
    });
    expect(host.listeners.get("misty://dictation")?.size).toBe(0);
  });

  it("shows what it hears and cleans up longer dictation before typing it", async () => {
    await started({ style: "formal", dictionary: ["Misty"], language: "en" });
    host.emit("misty://dictation", { turn: 1, phase: "start" });
    await settle();
    expect(pill()).toMatchObject({ phase: "listening", text: "", locked: false });
    host.emit("misty://dictation-audio", { turn: 1, pcm: "AAAA", power: 0.1 });
    host.emit("misty://dictation-audio", { turn: 2, pcm: "BBBB", power: 0.9 });
    await settle();
    expect(session.push).toHaveBeenCalledWith("mic", "AAAA");
    expect(session.push).toHaveBeenCalledTimes(1);
    expect(pill()).toMatchObject({ power: 0.1 });
    host.emit("misty://dictation", { turn: 1, phase: "lock" });
    expect(pill()).toMatchObject({ locked: true });
    heardBy({ kind: "heard", input: "mic", text: " hello there ", start: 0, end: 1, words: [] });
    heardBy({ kind: "heard", input: "mic", text: "  ", start: 0, end: 1, words: [] });
    heardBy({ kind: "heard", input: "mic", text: "Misty friend", start: 1, end: 2, words: [] });
    expect(pill()).toMatchObject({ text: "hello there Misty friend" });
    host.emit("misty://dictation", { turn: 1, phase: "finish" });
    await settle();
    await settle();
    expect(session.stop).toHaveBeenCalled();
    expect(cleanup).toHaveBeenCalledWith(
      { text: "hello there Misty friend", style: "formal", dictionary: ["Misty"], language: "en" },
      undefined,
    );
    expect(calls("voice_dictation_insert")).toEqual([
      { text: "hello there Misty friend.", force: false },
    ]);
    expect(pill()).toMatchObject({ phase: "done" });
  });

  it("types short dictation as said, and keeps the words when cleanup fails", async () => {
    await started();
    await dictate(1, ["hi there"]);
    expect(cleanup).not.toHaveBeenCalled();
    expect(calls("voice_dictation_insert").at(-1)).toEqual({ text: "hi there", force: false });
    cleanup.mockRejectedValue(new Error("engine down"));
    await dictate(2, ["one two three"]);
    expect(calls("voice_dictation_insert").at(-1)).toEqual({ text: "one two three", force: false });
    cleanup.mockResolvedValue({ text: "" });
    await dictate(3, ["four five six"]);
    expect(calls("voice_dictation_insert").at(-1)).toEqual({ text: "four five six", force: false });
  });

  it("skips cleanup when it is off", async () => {
    await started({ cleanup: false });
    await dictate(1, ["one two three four"]);
    expect(cleanup).not.toHaveBeenCalled();
  });

  it("types into Misty's own focused field, or forces the paste when none takes it", async () => {
    await started({ cleanup: false });
    host.commands.voice_dictation_insert = () => ({ inserted: "misty" });
    const field = document.createElement("input");
    document.body.append(field);
    field.focus();
    await dictate(1, ["hello"]);
    expect(field.value).toBe("hello");
    expect(calls("voice_dictation_insert")).toHaveLength(1);
    field.blur();
    field.remove();
    await dictate(2, ["again"]);
    expect(calls("voice_dictation_insert").at(-1)).toEqual({ text: "again", force: true });
  });

  it("says when the words went to the clipboard instead", async () => {
    await started({ cleanup: false });
    host.commands.voice_dictation_insert = () => ({ inserted: "clipboard" });
    await dictate(1, ["hello"]);
    expect(pill()).toMatchObject({
      phase: "notice",
      note: expect.stringContaining("Accessibility"),
    });
    host.commands.voice_dictation_insert = () => ({ inserted: "not-allowed" });
    await dictate(2, ["hello"]);
    expect(pill()).toMatchObject({ phase: "notice", note: expect.stringContaining("not now") });
    host.commands.voice_dictation_insert = () => ({ inserted: "keys-held" });
    await dictate(3, ["hello"]);
    expect(pill()).toMatchObject({ phase: "notice", note: "Your words are on the clipboard." });
  });

  it("says when nothing was caught", async () => {
    await started();
    await dictate(1, []);
    expect(pill()).toMatchObject({ phase: "notice", note: "Didn't catch anything." });
    expect(calls("voice_dictation_insert")).toEqual([]);
  });

  it("hands dictation to an agent named at its start", async () => {
    const vocative = { agent: { id: "a1", name: "Scout" }, message: "check the build" };
    routing.findVocative.mockReturnValue(vocative);
    await started();
    await dictate(1, ["hey Scout check the build"]);
    expect(routing.findVocative).toHaveBeenCalledWith("hey Scout check the build");
    expect(routing.routeToAgent).toHaveBeenCalledWith(vocative);
    expect(pill()).toMatchObject({ phase: "done", note: "Sent to Scout" });
    expect(calls("voice_dictation_insert")).toEqual([]);
    routing.routeToAgent.mockRejectedValue(new Error("Scout is busy"));
    await dictate(2, ["hey Scout again"]);
    expect(pill()).toMatchObject({ phase: "notice", note: "Scout is busy" });
    routing.routeToAgent.mockRejectedValue("nope");
    await dictate(3, ["hey Scout again"]);
    expect(pill()).toMatchObject({ note: "That agent couldn't take it." });
  });

  it("doesn't look for agents when hand-off is off", async () => {
    await started({ agentHandoff: false, cleanup: false });
    await dictate(1, ["hey Scout"]);
    expect(routing.findVocative).not.toHaveBeenCalled();
    expect(calls("voice_dictation_insert")).toEqual([{ text: "hey Scout", force: false }]);
  });

  it("stops and says so when hearing fails or can't start", async () => {
    await started();
    host.emit("misty://dictation", { turn: 1, phase: "start" });
    await settle();
    heardBy({ kind: "failed", error: "mic" });
    expect(pill()).toMatchObject({ phase: "notice", note: "Dictation stopped." });
    vi.mocked(hear).mockRejectedValueOnce(new Error("No hearing model"));
    host.emit("misty://dictation", { turn: 2, phase: "start" });
    await settle();
    await settle();
    expect(pill()).toMatchObject({ phase: "notice", note: "No hearing model" });
    expect(calls("voice_dictation_stop")).toHaveLength(1);
    vi.mocked(hear).mockRejectedValueOnce("nope");
    host.emit("misty://dictation", { turn: 3, phase: "start" });
    await settle();
    await settle();
    expect(pill()).toMatchObject({ note: "Dictation couldn't start." });
  });

  it("drops a cancelled or failed turn and hides the pill", async () => {
    await started();
    host.emit("misty://dictation", { turn: 1, phase: "start" });
    await settle();
    host.emit("misty://dictation", { turn: 1, phase: "cancel" });
    await settle();
    expect(session.stop).toHaveBeenCalled();
    expect(calls("voice_dictation_pill_hide")).toHaveLength(1);
    host.emit("misty://dictation", { turn: 1, phase: "finish" });
    await settle();
    expect(calls("voice_dictation_insert")).toEqual([]);
    host.emit("misty://dictation", { turn: 2, phase: "start" });
    await settle();
    host.emit("misty://dictation", { turn: 2, phase: "error", message: "Shortcut lost" });
    expect(pill()).toMatchObject({ phase: "notice", note: "Shortcut lost" });
    host.emit("misty://dictation", { turn: 3, phase: "start" });
    await settle();
    host.emit("misty://dictation", { turn: 3, phase: "error" });
    expect(pill()).toMatchObject({ note: "Dictation stopped." });
    host.emit("misty://dictation", { turn: 9, phase: "lock" });
    expect(pill()).toMatchObject({ locked: false });
  });

  it("stops from the pill and hides it after a finished turn", async () => {
    await started({ cleanup: false });
    host.emit("misty://dictation-pill-stop", {});
    expect(calls("voice_dictation_stop")).toHaveLength(1);
    vi.useFakeTimers();
    host.emit("misty://dictation", { turn: 1, phase: "start" });
    await vi.advanceTimersByTimeAsync(0);
    heardBy({ kind: "heard", input: "mic", text: "done", start: 0, end: 0, words: [] });
    host.emit("misty://dictation", { turn: 1, phase: "finish" });
    await vi.advanceTimersByTimeAsync(0);
    expect(pill()).toMatchObject({ phase: "done" });
    expect(calls("voice_dictation_pill_hide")).toHaveLength(0);
    await vi.advanceTimersByTimeAsync(1400);
    expect(calls("voice_dictation_pill_hide")).toHaveLength(1);
  });
});
