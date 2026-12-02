import { renderHook, waitFor } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";

const host = vi.hoisted(() => {
  const listeners = new Map<string, Set<(event: { payload: unknown }) => void>>();
  const commands: Record<string, (args?: Record<string, unknown>) => unknown> = {};
  return {
    listeners,
    commands,
    emit(name: string, payload: unknown) {
      for (const listener of listeners.get(name) ?? []) listener({ payload });
    },
    count(name: string) {
      return listeners.get(name)?.size ?? 0;
    },
  };
});

vi.mock("@/shared/platform/tauri", () => import("@/tests/mocks/tauri_host"));
vi.mock("@tauri-apps/api/core", () => ({
  invoke: vi.fn(async (command: string, args?: Record<string, unknown>) => {
    const handler = host.commands[command];
    if (!handler) throw new Error(`unexpected ${command}`);
    return handler(args);
  }),
}));
vi.mock("@tauri-apps/api/event", () => ({
  listen: vi.fn(async (name: string, listener: (event: { payload: unknown }) => void) => {
    const set = host.listeners.get(name) ?? new Set();
    set.add(listener);
    host.listeners.set(name, set);
    return () => set.delete(listener);
  }),
}));

import { invoke } from "@tauri-apps/api/core";
import { useSettingsStore } from "@/features/settings";
import { deferred } from "@/tests/deferred";
import {
  chosenVoice,
  copyAnswer,
  hear,
  listen,
  onCall,
  openReading,
  outputMuted,
  previewVoice,
  recognitionLanguage,
  recognitionLanguages,
  recognizeAudio,
  recognizeAudioWords,
  recognizeFile,
  renderSpeech,
  say,
  soundOn,
  SPEECH_CHANGED,
  speechSupport,
  stopSaying,
  useSpeechSupport,
  type HearingEvent,
} from "./speech";

const invoked = vi.mocked(invoke);

function voice(values: Record<string, string>) {
  useSettingsStore.setState({ settings: { path: "test", document: { voice: values } } } as never);
}

function calls(command: string) {
  return invoked.mock.calls.filter(([name]) => name === command).map(([, args]) => args);
}

const flush = () => new Promise((resolve) => setTimeout(resolve, 0));

beforeEach(() => {
  invoked.mockClear();
  host.listeners.clear();
  for (const key of Object.keys(host.commands)) delete host.commands[key];
  voice({});
});

describe("what speech this computer has", () => {
  it("reads support, and says none when it can't ask", async () => {
    host.commands.speech_support = () => ({ recognition: true, speaking: false });
    expect(await speechSupport()).toEqual({ recognition: true, speaking: false });
    host.commands.speech_support = () => {
      throw new Error("no");
    };
    expect(await speechSupport()).toEqual({ recognition: false, speaking: false });
  });

  it("asks again when speech or models change", async () => {
    let recognition = false;
    host.commands.speech_support = () => ({ recognition, speaking: true });
    const { result, unmount } = renderHook(() => useSpeechSupport());
    await waitFor(() => expect(result.current).toEqual({ recognition: false, speaking: true }));
    recognition = true;
    window.dispatchEvent(new CustomEvent(SPEECH_CHANGED));
    await waitFor(() => expect(result.current?.recognition).toBe(true));
    recognition = false;
    await waitFor(() => expect(host.count("misty://models-changed")).toBe(1));
    host.emit("misty://models-changed", {});
    await waitFor(() => expect(result.current?.recognition).toBe(false));
    unmount();
    const asked = calls("speech_support").length;
    const more = [renderHook(() => useSpeechSupport()), renderHook(() => useSpeechSupport())];
    expect(more.map(({ result }) => result.current)).toEqual([
      { recognition: false, speaking: true },
      { recognition: false, speaking: true },
    ]);
    expect(host.count("misty://models-changed")).toBe(1);
    expect(host.count("misty://apps-changed")).toBe(1);
    expect(calls("speech_support")).toHaveLength(asked);
    for (const hook of more) hook.unmount();
  });
});

describe("recognition languages", () => {
  it("leaves the language to the model when automatic", () => {
    expect(recognitionLanguage()).toBeUndefined();
    expect(recognitionLanguages()).toEqual([undefined]);
  });

  it("names regions for known languages and adds a second one", () => {
    voice({ language: "pt", second_language: "ja" });
    expect(recognitionLanguage()).toBe("pt-BR");
    expect(recognitionLanguages()).toEqual(["pt-BR", "ja-JP"]);
    voice({ language: "sv", second_language: "sv" });
    expect(recognitionLanguages()).toEqual(["sv"]);
    voice({ language: "en", second_language: "none" });
    expect(recognitionLanguages()).toEqual(["en-US"]);
  });
});

describe("recognizing recordings", () => {
  it("recognizes a file on disk", async () => {
    host.commands.speech_recognize_file = () => "hello";
    expect(await recognizeFile("/tmp/a.wav")).toBe("hello");
    expect(calls("speech_recognize_file")).toEqual([{ path: "/tmp/a.wav" }]);
  });

  it("sends audio as base64 with its type", async () => {
    host.commands.speech_recognize_audio = () => "hi there";
    host.commands.speech_recognize_audio_words = () => [{ text: "hi", start: 0, end: 0.4 }];
    const audio = new Blob([new Uint8Array([104, 105])], { type: "audio/webm" });
    expect(await recognizeAudio(audio)).toBe("hi there");
    expect(calls("speech_recognize_audio")).toEqual([{ audio: "aGk=", mime: "audio/webm" }]);
    expect(await recognizeAudioWords(audio)).toEqual([{ text: "hi", start: 0, end: 0.4 }]);
  });
});

describe("hearing", () => {
  it("passes on what its own session heard, including events that arrive early", async () => {
    const started = deferred<number>();
    host.commands.speech_hear_start = () => started.promise;
    host.commands.speech_hear_stop = () => {
      host.emit("misty://speech", { session: 7, kind: "closed" });
    };
    host.commands.speech_hear_mic = () => undefined;
    host.commands.speech_hear_push = () => undefined;
    const events: HearingEvent[] = [];
    const opening = hear((event) => events.push(event));
    await flush();
    host.emit("misty://speech", { session: 7, kind: "started", input: "mic" });
    host.emit("misty://speech", { session: 3, kind: "started", input: "other" });
    started.resolve(7);
    const session = await opening;
    host.emit("misty://speech", { session: 7, kind: "heard", input: "mic", text: "hello" });
    host.emit("misty://speech", { session: 7, kind: "heard" });
    host.emit("misty://speech", { session: 7, kind: "stopped" });
    host.emit("misty://speech", { session: 7, kind: "failed" });
    host.emit("misty://speech", { session: 2, kind: "failed", error: "not ours" });
    expect(events).toEqual([
      { kind: "started", input: "mic" },
      { kind: "heard", input: "mic", text: "hello", start: 0, end: 0, words: [] },
      { kind: "heard", input: "", text: "", start: 0, end: 0, words: [] },
      { kind: "stopped", input: "" },
      { kind: "failed", error: "" },
    ]);
    await session.mic("mic");
    session.push("mic", "AAAA");
    await session.stop();
    expect(calls("speech_hear_mic")).toEqual([{ session: 7, input: "mic" }]);
    expect(calls("speech_hear_push")).toEqual([{ session: 7, input: "mic", pcm: "AAAA" }]);
    expect(calls("speech_hear_stop")).toEqual([{ session: 7 }]);
    expect(host.count("misty://speech")).toBe(0);
    session.push("mic", "BBBB");
    await flush();
    expect(calls("speech_hear_push")).toHaveLength(1);
    expect(session.stop()).toBe(session.stop());
  });

  it("stops listening when the session can't start", async () => {
    host.commands.speech_hear_start = () => {
      throw new Error("no model");
    };
    await expect(hear(() => undefined)).rejects.toThrow("no model");
    expect(host.count("misty://speech")).toBe(0);
  });

  it("reports the first failed push once, and ignores reset and remove failures", async () => {
    host.commands.speech_hear_start = () => 1;
    host.commands.speech_hear_push = () => {
      throw "pipe broke";
    };
    const events: HearingEvent[] = [];
    const session = await hear((event) => events.push(event));
    session.push("mic", "A");
    session.push("mic", "B");
    session.reset("mic");
    session.remove("mic");
    await flush();
    expect(events).toEqual([{ kind: "failed", error: "pipe broke" }]);
    expect(calls("speech_hear_reset")).toEqual([{ session: 1, input: "mic" }]);
    expect(calls("speech_hear_remove")).toEqual([{ session: 1, input: "mic" }]);
  });

  it("closes the session when the page goes away", async () => {
    host.commands.speech_hear_start = () => 4;
    host.commands.speech_hear_stop = () => {
      host.emit("misty://speech", { session: 4, kind: "closed" });
    };
    await hear(() => undefined);
    window.dispatchEvent(new Event("pagehide"));
    await vi.waitFor(() => expect(calls("speech_hear_stop")).toContainEqual({ session: 4 }));
  });
});

describe("listening on the microphone", () => {
  it("gathers what was heard and gives it back when stopped", async () => {
    host.commands.speech_hear_start = () => 9;
    host.commands.speech_hear_mic = () => undefined;
    host.commands.speech_hear_stop = () => {
      host.emit("misty://speech", { session: 9, kind: "closed" });
    };
    const heard: { text: string; final: boolean; error?: string }[] = [];
    const listening = await listen((update) => heard.push(update));
    host.emit("misty://speech", { session: 9, kind: "heard", input: "mic", text: " Hello " });
    host.emit("misty://speech", { session: 9, kind: "heard", input: "mic", text: "  " });
    host.emit("misty://speech", { session: 9, kind: "heard", input: "mic", text: "world" });
    host.emit("misty://speech", { session: 9, kind: "failed", error: "mic lost" });
    expect(await listening.stop()).toBe("Hello world");
    expect(heard).toEqual([
      { text: "Hello", final: false },
      { text: "Hello world", final: false },
      { text: "Hello world", final: false, error: "mic lost" },
      { text: "Hello world", final: true },
    ]);
  });

  it("stops the session when the microphone won't open", async () => {
    host.commands.speech_hear_start = () => 2;
    host.commands.speech_hear_mic = () => {
      throw new Error("denied");
    };
    host.commands.speech_hear_stop = () => {
      host.emit("misty://speech", { session: 2, kind: "closed" });
    };
    await expect(listen(() => undefined)).rejects.toThrow("denied");
    expect(calls("speech_hear_stop")).toEqual([{ session: 2 }]);
  });
});

describe("speaking", () => {
  it("says text in the chosen voice and rate", async () => {
    voice({ speaking_voice: "qwen-ryan", speaking_rate: "1.25" });
    host.commands.speech_say = () => undefined;
    host.commands.speech_preview = () => undefined;
    host.commands.speech_render = () => ({ pcm: "AA", rate: 24000 });
    await say("Hello", "");
    await say("Hi", "qwen-vivian");
    await previewVoice("qwen-ryan", "Sample");
    expect(await renderSpeech("Hello")).toEqual({ pcm: "AA", rate: 24000 });
    expect(calls("speech_say")).toEqual([
      { text: "Hello", voice: undefined, rate: 1.25 },
      { text: "Hi", voice: "qwen-vivian", rate: 1.25 },
    ]);
    expect(calls("speech_preview")).toEqual([{ voice: "qwen-ryan", text: "Sample" }]);
    expect(calls("speech_render")).toEqual([{ text: "Hello", voice: undefined, rate: 1.25 }]);
    expect(chosenVoice()).toBe("qwen-ryan");
    voice({});
    expect(chosenVoice()).toBeUndefined();
  });

  it("answers small questions safely when native code fails", async () => {
    expect(await outputMuted()).toBe(false);
    expect(await onCall()).toBe(false);
    expect(await stopSaying()).toBeUndefined();
    host.commands.speech_output_muted = () => true;
    host.commands.speech_on_call = () => true;
    host.commands.speech_sound_on = () => undefined;
    host.commands.speech_copy_answer = () => undefined;
    expect(await outputMuted()).toBe(true);
    expect(await onCall()).toBe(true);
    await soundOn();
    await copyAnswer("text");
    expect(calls("speech_copy_answer")).toEqual([{ text: "text" }]);
  });
});

describe("reading aloud", () => {
  it("sends sentences in order and tells listeners how far it has got", async () => {
    voice({ speaking_rate: "0.75" });
    host.commands.speech_reading_start = () => 5;
    host.commands.speech_reading_add = () => undefined;
    host.commands.speech_reading_end = () => undefined;
    const reading = openReading("qwen-ryan");
    const begun: number[] = [];
    const stop = reading.onBegin((count) => begun.push(count));
    host.emit("misty://speech-said", { reading: 5, index: 0 });
    reading.add("First.");
    reading.add("  ");
    reading.add("Second.");
    await vi.waitFor(() => expect(calls("speech_reading_add")).toHaveLength(2));
    expect(calls("speech_reading_start")).toEqual([{ voice: "qwen-ryan", rate: 0.75 }]);
    expect(calls("speech_reading_add")).toEqual([
      { reading: 5, text: "First." },
      { reading: 5, text: "Second." },
    ]);
    expect(reading.started()).toBe(1);
    host.emit("misty://speech-said", { reading: 5, index: 1 });
    host.emit("misty://speech-said", { reading: 6, index: 4 });
    expect(reading.started()).toBe(2);
    host.emit("misty://speech-said", { reading: 5, done: true });
    expect(reading.started()).toBe(Number.MAX_SAFE_INTEGER);
    stop();
    await reading.end();
    expect(calls("speech_reading_end")).toEqual([{ reading: 5 }]);
    expect(begun).toEqual([1, 2, Number.MAX_SAFE_INTEGER]);
    expect(host.count("misty://speech-said")).toBe(0);
  });

  it("counts as over when the reading can't start", async () => {
    host.commands.speech_reading_start = () => {
      throw new Error("no voice");
    };
    const reading = openReading();
    const begun: number[] = [];
    reading.onBegin((count) => begun.push(count));
    reading.add("Words.");
    await reading.end();
    expect(reading.started()).toBe(Number.MAX_SAFE_INTEGER);
    expect(begun).toContain(Number.MAX_SAFE_INTEGER);
    expect(calls("speech_reading_add")).toEqual([]);
    expect(calls("speech_reading_end")).toEqual([]);
  });
});
