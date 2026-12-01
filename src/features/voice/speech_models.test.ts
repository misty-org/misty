import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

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
vi.mock("@misty/ui", async (original) => ({
  ...(await original<object>()),
  notify: vi.fn(),
}));

import { invoke } from "@tauri-apps/api/core";
import { notify } from "@misty/ui";
import { useSettingsStore } from "@/features/settings";
import { deferred } from "@/tests/deferred";
import { SPEECH_CHANGED } from "./speech";
import {
  apply,
  chooseHearing,
  chooseMistyVoice,
  covers,
  ensureSpeech,
  personLanguages,
  rankHearing,
  useSpeechModels,
  watchSpeechSetup,
  type HearingModelView,
  type Machine,
} from "./speech_models";

const invoked = vi.mocked(invoke);
const updateSetting = vi.fn();

function model(id: string, more: Partial<HearingModelView> = {}): HearingModelView {
  return {
    id,
    name: `Model ${id}`,
    maker: "Maker",
    source: "https://example.com",
    license: "MIT",
    languages: ["en"],
    package: { url: "", sha256: "", size: 100_000_000 },
    disk_mb: 200,
    memory_mb: 500,
    installed: false,
    outdated: false,
    packageKey: id,
    description: "",
    detects_language: false,
    family: "whisper",
    accuracy: 2,
    speed: 2,
    words: false,
    ...more,
  };
}

const roomy: Machine = { memoryMb: 16_000, cores: 8, appleSilicon: true, diskFreeMb: 50_000 };

function voice(values: Record<string, string | boolean>) {
  useSettingsStore.setState({
    settings: { path: "test", document: { voice: values } },
    updateSetting,
  } as never);
}

function catalog(hearing: HearingModelView[], more: Record<string, unknown> = {}) {
  return { hearing, supportInstalled: true, machine: roomy, installing: [], ...more };
}

function calls(command: string) {
  return invoked.mock.calls.filter(([name]) => name === command).map(([, args]) => args);
}

beforeEach(() => {
  localStorage.clear();
  invoked.mockClear();
  vi.mocked(notify).mockClear();
  updateSetting.mockReset();
  for (const key of Object.keys(host.commands)) delete host.commands[key];
  host.commands.speech_use = () => undefined;
  useSpeechModels.setState({ catalog: null, error: null, progress: {}, failures: {} });
  voice({ language: "en" });
});

afterEach(() => {
  vi.restoreAllMocks();
});

describe("which languages the person speaks", () => {
  it("uses the system language when set to automatic", () => {
    vi.spyOn(navigator, "language", "get").mockReturnValue("fr-CA");
    voice({ language: "auto" });
    expect(personLanguages()).toEqual(["fr"]);
  });

  it("adds a second language only when it differs", () => {
    voice({ language: "de", second_language: "es" });
    expect(personLanguages()).toEqual(["de", "es"]);
    voice({ language: "de", second_language: "de" });
    expect(personLanguages()).toEqual(["de"]);
    expect(personLanguages("ja")).toEqual(["ja", "de"]);
  });

  it("knows which models cover them", () => {
    expect(covers({ languages: ["*"] }, ["ko", "en"])).toBe(true);
    expect(covers({ languages: ["en", "es"] }, ["en", "es"])).toBe(true);
    expect(covers({ languages: ["en"] }, ["en", "es"])).toBe(false);
  });
});

describe("ranking hearing models", () => {
  it("prefers the most accurate, then fastest, then smallest, keeping multilingual last", () => {
    const ranked = rankHearing(
      [
        model("multi", { languages: ["*"], accuracy: 3, speed: 3 }),
        model("big", { accuracy: 3, speed: 2, disk_mb: 900 }),
        model("small", { accuracy: 3, speed: 2, disk_mb: 100 }),
        model("quick", { accuracy: 2, speed: 3 }),
        model("spanish", { languages: ["es"], accuracy: 3 }),
      ],
      ["en"],
      roomy,
    );
    expect(ranked.map((entry) => entry.id)).toEqual(["small", "big", "quick", "multi"]);
  });

  it("leaves out models the computer can't hold, unless none fits", () => {
    const tight: Machine = { memoryMb: 1_000, cores: 8, appleSilicon: true, diskFreeMb: 300 };
    const ranked = rankHearing(
      [
        model("huge", { memory_mb: 900, accuracy: 3 }),
        model("bulky", { disk_mb: 400 }),
        model("kept", { disk_mb: 400, installed: true }),
        model("fits", { memory_mb: 300, disk_mb: 100, package: { url: "", sha256: "", size: 0 } }),
      ],
      ["en"],
      tight,
    );
    expect(ranked.map((entry) => entry.id)).toEqual(["fits", "kept"]);
    const none = rankHearing([model("huge", { memory_mb: 9_000 })], ["en"], tight);
    expect(none.map((entry) => entry.id)).toEqual(["huge"]);
  });

  it("picks fast models on a modest computer and skips ones measured slow", () => {
    const modest: Machine = { memoryMb: 16_000, cores: 4, appleSilicon: false, diskFreeMb: null };
    const models = [
      model("careful", { accuracy: 3, speed: 1 }),
      model("brisk", { accuracy: 2, speed: 2 }),
      model("measured", { accuracy: 3, speed: 3 }),
    ];
    localStorage.setItem("misty.speech.slow", JSON.stringify(["measured"]));
    expect(rankHearing(models, ["en"], modest).map((entry) => entry.id)).toEqual(["brisk"]);
    localStorage.setItem("misty.speech.slow", "not json");
    expect(rankHearing(models, ["en"], modest)[0]?.id).toBe("measured");
  });
});

describe("the speech models store", () => {
  it("loads the catalog, and says when it can't", async () => {
    host.commands.speech_catalog = () => catalog([model("a")]);
    await useSpeechModels.getState().load();
    expect(useSpeechModels.getState().catalog?.hearing[0]?.id).toBe("a");
    host.commands.speech_catalog = () => {
      throw new Error("offline");
    };
    await useSpeechModels.getState().load();
    expect(useSpeechModels.getState().error).toBe("offline");
    host.commands.speech_catalog = () => {
      throw "nope";
    };
    await useSpeechModels.getState().load();
    expect(useSpeechModels.getState().error).toBe("Speech models couldn't load.");
  });

  it("shows download progress while installing, then says it is ready", async () => {
    const installing = deferred<void>();
    host.commands.speech_install = () => installing.promise;
    host.commands.speech_catalog = () => catalog([model("a", { installed: true })]);
    const changed = vi.fn();
    window.addEventListener(SPEECH_CHANGED, changed);
    const done = useSpeechModels.getState().install("a");
    expect(useSpeechModels.getState().progress.a).toEqual({
      received: 0,
      total: 0,
      phase: "downloading",
    });
    host.emit("misty://speech-install", { id: "a", received: 50, total: 200 });
    expect(useSpeechModels.getState().progress.a).toEqual({
      received: 50,
      total: 200,
      phase: "downloading",
    });
    host.emit("misty://speech-install", { id: "a", phase: "unpacking" });
    expect(useSpeechModels.getState().progress.a).toEqual({
      received: 50,
      total: 200,
      phase: "unpacking",
    });
    host.emit("misty://speech-install", { id: "a", phase: "done" });
    expect(useSpeechModels.getState().progress.a?.phase).toBe("unpacking");
    installing.resolve();
    await done;
    expect(useSpeechModels.getState().progress.a).toBeUndefined();
    expect(calls("speech_install")).toEqual([{ id: "a" }]);
    await vi.waitFor(() => expect(notify).toHaveBeenCalledWith({ message: "Model a is ready" }));
    expect(changed).toHaveBeenCalled();
    window.removeEventListener(SPEECH_CHANGED, changed);
  });

  it("keeps why a download failed", async () => {
    host.commands.speech_install = () => {
      throw new Error("disk full");
    };
    host.commands.speech_catalog = () => catalog([model("a")]);
    await useSpeechModels.getState().install("a");
    expect(useSpeechModels.getState().failures).toEqual({ a: "disk full" });
    expect(useSpeechModels.getState().progress).toEqual({});
    host.commands.speech_install = () => {
      throw "refused";
    };
    await useSpeechModels.getState().install("b");
    expect(useSpeechModels.getState().failures.b).toBe("refused");
    host.commands.speech_install = () => undefined;
    await useSpeechModels.getState().install("a");
    expect(useSpeechModels.getState().failures.a).toBeUndefined();
  });

  it("removes a model and reloads", async () => {
    host.commands.speech_remove = () => undefined;
    host.commands.speech_catalog = () => catalog([]);
    await useSpeechModels.getState().remove("a");
    expect(calls("speech_remove")).toEqual([{ id: "a" }]);
    expect(useSpeechModels.getState().catalog?.hearing).toEqual([]);
  });

  it("saves the chosen hearing model and voice", () => {
    chooseHearing("a");
    chooseMistyVoice("v1");
    expect(updateSetting).toHaveBeenCalledWith("voice", "hearing_model", "a");
    expect(updateSetting).toHaveBeenCalledWith("voice", "speaking_voice", "v1");
  });
});

describe("setting speech up", () => {
  it("picks the best model, downloads it and puts it to use", async () => {
    host.commands.speech_catalog = () => catalog([model("ok", { accuracy: 1 }), model("best")]);
    host.commands.speech_install = () => undefined;
    host.commands.speech_measure = () => 0.2;
    await ensureSpeech();
    expect(updateSetting).toHaveBeenCalledWith("voice", "hearing_model", "best");
    expect(calls("speech_install")).toEqual([{ id: "best" }]);
    expect(calls("speech_use").at(-1)).toEqual({
      hearing: "best",
      voice: null,
      language: "en",
      rate: 1,
    });
  });

  it("keeps a chosen model that's already here", async () => {
    voice({ language: "en", hearing_model: "mine", speaking_voice: "v2", speaking_rate: "1.5" });
    host.commands.speech_catalog = () =>
      catalog([model("mine", { installed: true, accuracy: 1 }), model("best")]);
    await ensureSpeech();
    expect(updateSetting).not.toHaveBeenCalled();
    expect(calls("speech_install")).toEqual([]);
    expect(calls("speech_use").at(-1)).toEqual({
      hearing: "mine",
      voice: "v2",
      language: "en",
      rate: 1.5,
    });
  });

  it("replaces a chosen model that doesn't hear the person's language", async () => {
    voice({ language: "es", hearing_model: "english" });
    host.commands.speech_catalog = () =>
      catalog([model("english", { installed: true }), model("spanish", { languages: ["es"] })]);
    host.commands.speech_install = () => undefined;
    host.commands.speech_measure = () => {
      throw new Error("no");
    };
    await ensureSpeech();
    expect(updateSetting).toHaveBeenCalledWith("voice", "hearing_model", "spanish");
    expect(calls("speech_use").at(-1)).toMatchObject({ hearing: "spanish", language: "es" });
  });

  it("moves to the next model when the first runs slowly here", async () => {
    host.commands.speech_catalog = () => catalog([model("best", { accuracy: 3 }), model("next")]);
    host.commands.speech_install = () => undefined;
    host.commands.speech_measure = () => 2;
    await ensureSpeech();
    expect(JSON.parse(localStorage.getItem("misty.speech.slow") ?? "[]")).toEqual(["best"]);
    expect(updateSetting).toHaveBeenLastCalledWith("voice", "hearing_model", "next");
    expect(calls("speech_install")).toEqual([{ id: "best" }, { id: "next" }]);
    expect(calls("speech_use").at(-1)).toMatchObject({ hearing: "next" });
  });

  it("does nothing more when the catalog can't load", async () => {
    host.commands.speech_catalog = () => {
      throw new Error("offline");
    };
    await ensureSpeech();
    expect(calls("speech_use")).toEqual([]);
  });

  it("runs once more when asked again while picking", async () => {
    host.commands.speech_catalog = () => catalog([model("a", { installed: true })]);
    const first = ensureSpeech();
    const second = ensureSpeech();
    expect(second).toBe(first);
    await first;
    await vi.waitFor(() => expect(calls("speech_use").length).toBeGreaterThanOrEqual(4));
  });

  it("lets the model detect the language when two are spoken", async () => {
    voice({ language: "en", second_language: "fr", hearing_model: "h" });
    await apply();
    expect(calls("speech_use")).toEqual([{ hearing: "h", voice: null, language: null, rate: 1 }]);
  });

  it("sets speech up again only when its settings change", async () => {
    host.commands.speech_catalog = () => catalog([model("a", { installed: true })]);
    const stop = watchSpeechSetup();
    await vi.waitFor(() => expect(calls("speech_catalog")).toHaveLength(1));
    await vi.waitFor(() => expect(calls("speech_use").length).toBe(2));
    useSettingsStore.setState({
      settings: { path: "test", document: { voice: { language: "en" }, other: 1 } },
    } as never);
    useSettingsStore.setState({
      settings: { path: "test", document: { voice: { language: "es" } } },
    } as never);
    await vi.waitFor(() => expect(calls("speech_use").length).toBe(4));
    stop();
  });
});
