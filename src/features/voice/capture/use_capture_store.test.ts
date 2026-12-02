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
}));
vi.mock("@/features/voice/speech", () => ({ hear: vi.fn(), recognizeAudio: vi.fn() }));
vi.mock("./capture_api", () => ({
  captureAPI: { save: vi.fn(), renameSpeakers: vi.fn(), notes: vi.fn() },
}));

import { invoke } from "@tauri-apps/api/core";
import { useSettingsStore } from "@/features/settings";
import {
  hear,
  recognizeAudio,
  type HearingEvent,
  type HearingSession,
} from "@/features/voice/speech";
import { captureAPI } from "./capture_api";
import { noteAsk, askAboutCapturedNote } from "./open_note";
import { captureMicrophone, captureSystemAudio, transcribeAudioFile } from "./start_capture";
import { useCaptureStore } from "./use_capture_store";

const invoked = vi.mocked(invoke);
const api = vi.mocked(captureAPI);
let heardBy: (event: HearingEvent) => void;
let session: { push: ReturnType<typeof vi.fn>; stop: ReturnType<typeof vi.fn> };

const state = () => useCaptureStore.getState();

function calls(command: string) {
  return invoked.mock.calls.filter(([name]) => name === command).map(([, args]) => args);
}

function say(input: string, text: string, start: number) {
  heardBy({ kind: "heard", input, text, start, end: start + 1, words: [] });
}

function voice(values: Record<string, string>) {
  useSettingsStore.setState({ settings: { path: "test", document: { voice: values } } } as never);
}

beforeEach(() => {
  state().close();
  host.listeners.clear();
  invoked.mockClear();
  for (const key of Object.keys(host.commands)) delete host.commands[key];
  host.commands.voice_capture_start = () => 11;
  session = { push: vi.fn(), stop: vi.fn(async () => undefined) };
  vi.mocked(hear)
    .mockReset()
    .mockImplementation(async (onEvent) => {
      heardBy = onEvent;
      return session as unknown as HearingSession;
    });
  api.save.mockReset().mockResolvedValue({ id: "t1" });
  api.renameSpeakers.mockReset().mockResolvedValue(undefined);
  api.notes.mockReset();
  voice({});
});

describe("capturing what is said", () => {
  it("records the microphone, transcribes it live and saves it when stopped", async () => {
    voice({ language: "en" });
    const starting = captureMicrophone();
    expect(state().phase).toBe("starting");
    await starting;
    expect(state()).toMatchObject({ phase: "live", title: "Voice note" });
    expect(calls("voice_capture_start")).toEqual([
      { request: { mic: true, system: false, pids: [] } },
    ]);
    host.emit("misty://capture-audio", { session: 11, channel: "mic", pcm: "AAAA" });
    host.emit("misty://capture-audio", { session: 99, channel: "mic", pcm: "BBBB" });
    expect(session.push).toHaveBeenCalledWith("mic", "AAAA");
    expect(session.push).toHaveBeenCalledTimes(1);
    say("mic", "Hello there.", 0);
    expect(state().turns).toEqual([
      { speaker: "You", channel: "mic", start: 0, end: 1, text: "Hello there." },
    ]);
    host.emit("misty://capture-state", { session: 11, notice: "Microphone is quiet" });
    host.emit("misty://capture-state", { session: 3, error: "not ours" });
    expect(state().notice).toBe("Microphone is quiet");
    await captureMicrophone();
    expect(calls("voice_capture_start")).toHaveLength(1);
    await state().stop();
    expect(calls("voice_capture_stop")).toHaveLength(1);
    expect(session.stop).toHaveBeenCalled();
    expect(api.save).toHaveBeenCalledWith(
      expect.objectContaining({
        title: "Voice note",
        language: "en",
        source: { kind: "mic", url: undefined, title: "Voice note" },
        turns: [{ speaker: "You", channel: "mic", start: 0, end: 1, text: "Hello there." }],
      }),
    );
    expect(state()).toMatchObject({ phase: "done", transcriptId: "t1" });
  });

  it("listens to system audio with or without the microphone, as set", async () => {
    voice({ capture_sources: "system" });
    await captureSystemAudio();
    expect(calls("voice_capture_start").at(-1)).toEqual({
      request: { mic: false, system: true, pids: [] },
    });
    say("system", "Welcome.", 0);
    await state().stop();
    expect(api.save).toHaveBeenCalledWith(
      expect.objectContaining({
        language: "",
        source: expect.objectContaining({ kind: "system" }),
      }),
    );
    state().close();
    voice({ capture_sources: "mic-system" });
    await captureSystemAudio("Meeting");
    expect(calls("voice_capture_start").at(-1)).toEqual({
      request: { mic: true, system: true, pids: [] },
    });
    expect(state().title).toBe("Meeting");
  });

  it("says so when listening can't start", async () => {
    host.commands.voice_capture_start = () => {
      throw new Error("Screen Recording isn't allowed");
    };
    await captureSystemAudio();
    expect(state()).toMatchObject({ phase: "idle", notice: "Screen Recording isn't allowed" });
    vi.mocked(hear).mockRejectedValueOnce("nope");
    host.commands.voice_capture_start = () => 1;
    await captureMicrophone();
    expect(state()).toMatchObject({ phase: "idle", notice: "Listening couldn't start." });
    expect(calls("voice_capture_stop")).toHaveLength(2);
  });

  it("says nothing was heard, and keeps the transcript when saving fails", async () => {
    await captureMicrophone();
    await state().stop();
    expect(state()).toMatchObject({ phase: "idle", notice: "Nothing was heard." });
    expect(api.save).not.toHaveBeenCalled();
    await captureMicrophone();
    say("mic", "Keep this.", 0);
    api.save.mockRejectedValue(new Error("Server unreachable"));
    await state().stop();
    expect(state()).toMatchObject({ phase: "done", notice: "Server unreachable" });
    expect(state().turns).toHaveLength(1);
    expect(state().transcriptId).toBeUndefined();
  });

  it("mutes and unmutes the microphone", async () => {
    await state().toggleMute();
    expect(calls("voice_capture_mute")).toEqual([]);
    await captureMicrophone();
    await state().toggleMute();
    expect(state().muted).toBe(true);
    expect(calls("voice_capture_mute")).toEqual([{ muted: true }]);
    host.commands.voice_capture_mute = () => {
      throw new Error("no");
    };
    await state().toggleMute();
    expect(state()).toMatchObject({ muted: true, notice: "Couldn't unmute the microphone." });
    host.commands.voice_capture_mute = () => undefined;
    await state().toggleMute();
    host.commands.voice_capture_mute = () => {
      throw new Error("no");
    };
    await state().toggleMute();
    expect(state().notice).toBe("Couldn't mute the microphone.");
  });

  it("names speakers and saves the names to a saved transcript", async () => {
    state().show({ id: "", title: "File", turns: [], speakers: {} });
    state().rename("Speaker 1", "  Ana  ");
    expect(state().speakers).toEqual({ "Speaker 1": "Ana" });
    expect(api.renameSpeakers).not.toHaveBeenCalled();
    state().show({ id: "t9", title: "Call", turns: [], speakers: { "Speaker 1": "Ana" } });
    state().rename("Speaker 2", "x".repeat(100));
    expect(state().speakers["Speaker 2"]).toHaveLength(80);
    state().rename("Speaker 1", "Speaker 1");
    expect(state().speakers).not.toHaveProperty("Speaker 1");
    expect(api.renameSpeakers).toHaveBeenLastCalledWith("t9", { "Speaker 2": "x".repeat(80) });
    api.renameSpeakers.mockRejectedValue(new Error("offline"));
    state().rename("Speaker 2", "");
    await vi.waitFor(() => expect(state().notice).toBe("The name couldn't be saved."));
  });

  it("turns a saved transcript into a note", async () => {
    await state().makeNote("notes");
    expect(api.notes).not.toHaveBeenCalled();
    state().show({ id: "t1", title: "Call", turns: [], speakers: {} });
    state().setNotes("my notes");
    api.notes.mockResolvedValue({ note_id: "n1", space_id: "s1", title: "Call notes" });
    await state().makeNote("summary");
    expect(api.notes).toHaveBeenCalledWith("t1", {
      mode: "summary",
      user_notes: "my notes",
      note_id: undefined,
    });
    expect(state()).toMatchObject({
      phase: "done",
      noteId: "n1",
      noteSpaceId: "s1",
      title: "Call notes",
    });
    api.notes.mockResolvedValue({ note_id: "n1", title: "Again" });
    await state().makeNote("notes");
    expect(api.notes).toHaveBeenLastCalledWith("t1", {
      mode: "notes",
      user_notes: "my notes",
      note_id: "n1",
    });
    expect(state().noteSpaceId).toBe("s1");
    api.notes.mockRejectedValue(new Error("Engine not ready"));
    await state().makeNote("actions");
    expect(state()).toMatchObject({ phase: "done", notice: "Engine not ready" });
    useCaptureStore.setState({ phase: "working" });
    await state().makeNote("actions");
    expect(api.notes).toHaveBeenCalledTimes(3);
  });

  it("asks about the note it made", async () => {
    const ask = vi.fn(async () => undefined);
    noteAsk.provide(ask);
    await askAboutCapturedNote();
    expect(ask).not.toHaveBeenCalled();
    useCaptureStore.setState({ noteId: "n1", noteSpaceId: "s1", title: "Call notes" });
    await askAboutCapturedNote();
    expect(ask).toHaveBeenCalledWith({
      spaceId: "s1",
      context: [
        { id: "n1", kind: "note", title: "Call notes", href: "", source: "server", spaceId: "s1" },
      ],
    });
  });

  it("closing a live capture stops it", async () => {
    await captureMicrophone();
    state().close();
    expect(state().phase).toBe("idle");
    expect(session.stop).toHaveBeenCalled();
    await vi.waitFor(() => expect(calls("voice_capture_stop")).toHaveLength(1));
    await state().stop();
    expect(api.save).not.toHaveBeenCalled();
  });
});

describe("transcribing a file", () => {
  it("shows the file's words as one turn", async () => {
    vi.mocked(recognizeAudio).mockResolvedValue("  Hello from the file. ");
    const file = new File(["x"], "memo.m4a", { type: "audio/mp4" });
    const working = transcribeAudioFile(file);
    expect(state()).toMatchObject({ phase: "working", title: "memo.m4a" });
    await working;
    expect(state()).toMatchObject({
      phase: "done",
      turns: [{ speaker: "1", start: 0, end: 0, text: "Hello from the file." }],
    });
    vi.mocked(recognizeAudio).mockResolvedValue("  ");
    await transcribeAudioFile(file, "Memo");
    expect(state()).toMatchObject({ title: "Memo", turns: [] });
  });

  it("says when the file couldn't be transcribed", async () => {
    const file = new File(["x"], "memo.m4a");
    vi.mocked(recognizeAudio).mockRejectedValue(new Error("Unsupported audio"));
    await transcribeAudioFile(file);
    expect(state()).toMatchObject({ phase: "idle", notice: "Unsupported audio" });
    vi.mocked(recognizeAudio).mockRejectedValue("bad");
    await transcribeAudioFile(file);
    expect(state().notice).toBe("That file couldn't be transcribed.");
  });
});
