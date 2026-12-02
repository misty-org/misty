import { act, cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { NoticeViewport, TooltipProvider } from "@misty/ui";
import type { ReactNode } from "react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { SettingsContentProps } from "@/features/settings";

const voiceModel = vi.hoisted(() => ({
  state: null as { runsHere: boolean; installed: boolean } | null,
  voices: {
    voices: null as { key: string; name: string; gender: string; language: string }[] | null,
    error: null as string | null,
    retry: vi.fn(),
  },
}));

vi.mock("@/shared/platform/native_invoke", () => ({
  invoke: vi.fn(async () => {
    throw new Error("not here");
  }),
}));
vi.mock("@/features/settings", async () => ({
  useSettingsStore: (await import("@/features/settings/preferences/use_settings_store"))
    .useSettingsStore,
  DesktopSettingsRow: ({
    label,
    description,
    children,
  }: {
    label: string;
    description?: string;
    children: ReactNode;
  }) => (
    <div role="group" aria-label={label}>
      {description ? <p>{description}</p> : null}
      {children}
    </div>
  ),
  DesktopSettingsRowSkeleton: ({ label }: { label: string }) => (
    <div role="status" aria-label={`Waiting for ${label}`} />
  ),
}));
vi.mock("@/features/settings/SettingsControls", async (original) => {
  const Select = ({
    value,
    options,
    disabled,
    onValueChange,
  }: {
    value: string;
    options: { value: string; label: string }[];
    disabled?: boolean;
    onValueChange(value: string): void;
  }) => (
    <select
      value={value}
      disabled={disabled}
      onChange={(event) => onValueChange(event.target.value)}
    >
      {options.map((option) => (
        <option key={option.value} value={option.value}>
          {option.label}
        </option>
      ))}
    </select>
  );
  return {
    ...(await original<object>()),
    DropdownControl: Select,
    ChoiceControl: Select,
    SwitchControl: ({
      checked,
      disabled,
      onChange,
    }: {
      checked: boolean;
      disabled?: boolean;
      onChange(on: boolean): void;
    }) => (
      <input
        type="checkbox"
        checked={checked}
        disabled={disabled}
        onChange={(event) => onChange(event.target.checked)}
      />
    ),
    TextAreaControl: ({ value, onCommit }: { value: string; onCommit(value: string): void }) => (
      <textarea defaultValue={value} onBlur={(event) => onCommit(event.currentTarget.value)} />
    ),
  };
});
vi.mock("@/features/voice/speech_models", async (original) => ({
  ...(await original<object>()),
  chooseHearing: vi.fn(),
  chooseMistyVoice: vi.fn(),
  ensureSpeech: vi.fn(async () => undefined),
}));
vi.mock("@/features/voice/voice_model", () => ({
  useVoiceModel: () => voiceModel.state,
  useVoices: () => voiceModel.voices,
}));
vi.mock("@/features/voice/speech", async (original) => ({
  ...(await original<object>()),
  previewVoice: vi.fn(async () => undefined),
}));

import { useSettingsStore } from "@/features/settings/preferences/use_settings_store";
import { openExploreEvent } from "@/shared/lib/open_explore";
import { previewVoice } from "@/features/voice/speech";
import {
  chooseHearing,
  chooseMistyVoice,
  ensureSpeech,
  useSpeechModels,
  type HearingModelView,
} from "@/features/voice/speech_models";
import {
  ListeningSection,
  SpeakingSection,
  SpeechSection,
  VoiceModelsSection,
  VoiceSection,
} from "./VoiceSection";

const onSettingChange = vi.fn();

function model(id: string, more: Partial<HearingModelView> = {}): HearingModelView {
  return {
    id,
    name: `Model ${id}`,
    maker: "Maker",
    source: "",
    license: "MIT",
    languages: ["en"],
    package: { url: "", sha256: "", size: 0 },
    disk_mb: 500,
    memory_mb: 500,
    installed: true,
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

function catalog(hearing: HearingModelView[], installing: string[] = []) {
  useSpeechModels.setState({
    catalog: {
      hearing,
      supportInstalled: true,
      machine: { memoryMb: 16_000, cores: 8, appleSilicon: true, diskFreeMb: null },
      installing,
    },
    error: null,
  } as never);
}

function settingsProps(more: Partial<SettingsContentProps> = {}): SettingsContentProps {
  return {
    document: {},
    launchOnLogin: null,
    working: false,
    onSettingChange: vi.fn(),
    onLoad: vi.fn(async () => undefined),
    onShortcutChange: vi.fn(async () => undefined),
    onShortcutReassign: vi.fn(async () => undefined),
    onResetShortcuts: vi.fn(async () => undefined),
    shortcuts: null,
    app: null,
    ...more,
  };
}

function show(
  Section: (props: SettingsContentProps) => ReactNode,
  voice: Record<string, unknown> = {},
  working = false,
) {
  return render(
    <TooltipProvider>
      <Section {...settingsProps({ document: { voice }, working, onSettingChange })} />
      <NoticeViewport />
    </TooltipProvider>,
  );
}

const row = (name: string) => within(screen.getByRole("group", { name }));

beforeEach(() => {
  onSettingChange.mockReset();
  vi.mocked(chooseHearing).mockClear();
  vi.mocked(chooseMistyVoice).mockClear();
  vi.mocked(ensureSpeech).mockClear();
  vi.mocked(previewVoice).mockReset().mockResolvedValue(undefined);
  useSettingsStore.setState({
    settings: { path: "t", document: { voice: { language: "en" } } },
  } as never);
  useSpeechModels.setState({
    catalog: null,
    error: null,
    progress: {},
    failures: {},
    load: vi.fn(async () => undefined),
  } as never);
  voiceModel.state = null;
  voiceModel.voices = { voices: null, error: null, retry: vi.fn() };
});

afterEach(cleanup);

describe("dictation settings", () => {
  it("saves each choice", () => {
    show(VoiceSection);
    fireEvent.click(row("Dictation").getByRole("checkbox"));
    expect(onSettingChange).toHaveBeenCalledWith("voice", "dictation_enabled", false);
    fireEvent.click(row("Hands-free double-tap").getByRole("checkbox"));
    expect(onSettingChange).toHaveBeenCalledWith("voice", "dictation_hands_free", false);
    fireEvent.click(row("Hand off to agents by name").getByRole("checkbox"));
    expect(onSettingChange).toHaveBeenCalledWith("voice", "agent_handoff", false);
    fireEvent.change(row("AI cleanup").getByRole("combobox"), { target: { value: "casual" } });
    expect(onSettingChange).toHaveBeenCalledWith("voice", "dictation_cleanup", true);
    expect(onSettingChange).toHaveBeenCalledWith("voice", "dictation_style", "casual");
    onSettingChange.mockClear();
    fireEvent.change(row("AI cleanup").getByRole("combobox"), { target: { value: "off" } });
    expect(onSettingChange.mock.calls).toEqual([["voice", "dictation_cleanup", false]]);
    fireEvent.change(row("Dictation shortcut").getByRole("combobox"), {
      target: { value: row("Dictation shortcut").getAllByRole("option")[1]!.getAttribute("value") },
    });
    expect(onSettingChange).toHaveBeenLastCalledWith(
      "voice",
      "dictation_shortcut",
      expect.stringMatching(/^Right/),
    );
  });

  it("locks dictation's options while dictation is off", () => {
    show(VoiceSection, { dictation_enabled: false, dictation_cleanup: false });
    expect(row("Dictation shortcut").getByRole("combobox")).toHaveProperty("disabled", true);
    expect(row("Hands-free double-tap").getByRole("checkbox")).toHaveProperty("disabled", true);
    expect((row("AI cleanup").getByRole("combobox") as HTMLSelectElement).value).toBe("off");
  });
});

describe("speech settings", () => {
  it("loads the models, waiting with a placeholder", () => {
    show(SpeechSection);
    expect(useSpeechModels.getState().load).toHaveBeenCalled();
    expect(screen.getByRole("status", { name: "Waiting for Speech model" })).toBeTruthy();
  });

  it("says when the models couldn't load and tries again", () => {
    useSpeechModels.setState({ error: "Registry unreachable" });
    show(SpeechSection);
    expect(screen.getByText("Registry unreachable")).toBeTruthy();
    fireEvent.click(screen.getByRole("button", { name: "Try again" }));
    expect(useSpeechModels.getState().load).toHaveBeenCalledTimes(2);
  });

  it("sets the languages and the dictionary", () => {
    show(SpeechSection, { language: "en", dictionary: "Misty" });
    fireEvent.change(row("Language").getByRole("combobox"), { target: { value: "fr" } });
    fireEvent.change(row("Second language").getByRole("combobox"), { target: { value: "de" } });
    const dictionary = row("Personal dictionary").getByRole("textbox");
    fireEvent.change(dictionary, { target: { value: "Misty\nKura" } });
    fireEvent.blur(dictionary);
    expect(onSettingChange.mock.calls).toEqual([
      ["voice", "language", "fr"],
      ["voice", "second_language", "de"],
      ["voice", "dictionary", "Misty\nKura"],
    ]);
  });

  it("picks a hearing model, keeping the chosen one listed", () => {
    catalog([
      model("best", { accuracy: 3 }),
      model("spanish", { languages: ["es"], credit: "By the Spanish team" }),
    ]);
    show(SpeechSection, { language: "en", hearing_model: "spanish" });
    const picker = row("Speech model").getByRole("combobox") as HTMLSelectElement;
    expect(picker.value).toBe("spanish");
    expect(
      row("Speech model")
        .getAllByRole("option")
        .map((option) => option.textContent),
    ).toEqual(["Model spanish", "Model best"]);
    expect(screen.getByText("By the Spanish team")).toBeTruthy();
    fireEvent.change(picker, { target: { value: "best" } });
    expect(chooseHearing).toHaveBeenCalledWith("best");
    expect(ensureSpeech).toHaveBeenCalled();
  });

  it("says how a model's download is going", () => {
    catalog([model("a", { installed: false })], ["a"]);
    show(SpeechSection, { hearing_model: "a" });
    expect(screen.getByText("Downloading.")).toBeTruthy();
    act(() =>
      useSpeechModels.setState({
        progress: { a: { received: 25, total: 100, phase: "downloading" } },
      }),
    );
    expect(screen.getByText("Downloading, 25%.")).toBeTruthy();
    act(() =>
      useSpeechModels.setState({ progress: { a: { received: 0, total: 0, phase: "unpacking" } } }),
    );
    expect(screen.getByText("Unpacking on this computer.")).toBeTruthy();
  });

  it("offers to try a failed download again", () => {
    catalog([model("a", { installed: false })]);
    useSpeechModels.setState({ failures: { a: "disk full" } });
    show(SpeechSection, { hearing_model: "a" });
    expect(screen.getByText("Couldn't download: disk full")).toBeTruthy();
    fireEvent.click(screen.getByRole("button", { name: "Try again" }));
    expect(ensureSpeech).toHaveBeenCalled();
  });

  it("says a model isn't here yet", () => {
    catalog([model("a", { installed: false })]);
    show(SpeechSection, { hearing_model: "a" });
    expect(screen.getByText("Not on this computer yet.")).toBeTruthy();
  });
});

describe("speaking settings", () => {
  it("waits for the voice model, and shows nothing where it can't run", () => {
    const view = show(SpeakingSection);
    expect(screen.getByRole("status", { name: "Waiting for Voice" })).toBeTruthy();
    voiceModel.state = { runsHere: false, installed: false };
    view.rerender(
      <TooltipProvider>
        <SpeakingSection {...settingsProps({ onSettingChange })} />
      </TooltipProvider>,
    );
    expect(screen.queryByRole("group", { name: "Voice" })).toBeNull();
    expect(screen.getByRole("group", { name: "Speaking rate" })).toBeTruthy();
  });

  it("sends the person to Explore for a voice model", () => {
    voiceModel.state = { runsHere: true, installed: false };
    const opened = vi.fn();
    window.addEventListener(openExploreEvent, opened);
    show(SpeakingSection);
    fireEvent.click(screen.getByRole("button", { name: "Get a voice" }));
    expect((opened.mock.calls[0]![0] as CustomEvent).detail).toEqual({ tab: "speech" });
    window.removeEventListener(openExploreEvent, opened);
  });

  it("says when the voices couldn't load, and waits for them", () => {
    voiceModel.state = { runsHere: true, installed: true };
    voiceModel.voices = { voices: null, error: "Helper stopped", retry: vi.fn() };
    const view = show(SpeakingSection);
    fireEvent.click(screen.getByRole("button", { name: "Try again" }));
    expect(voiceModel.voices.retry).toHaveBeenCalled();
    voiceModel.voices = { voices: null, error: null, retry: vi.fn() };
    view.rerender(
      <TooltipProvider>
        <SpeakingSection {...settingsProps({ onSettingChange })} />
      </TooltipProvider>,
    );
    expect(screen.getByRole("status", { name: "Waiting for Voice" })).toBeTruthy();
  });

  it("picks a voice, plays it, and sets the rate", async () => {
    voiceModel.state = { runsHere: true, installed: true };
    voiceModel.voices = {
      voices: [
        { key: "qwen-ryan", name: "Ryan", gender: "male", language: "en" },
        { key: "qwen-aiden", name: "Aiden", gender: "male", language: "" },
      ],
      error: null,
      retry: vi.fn(),
    };
    show(SpeakingSection, { speaking_voice: "qwen-ryan" });
    const picker = row("Voice").getByRole("combobox") as HTMLSelectElement;
    expect(picker.value).toBe("qwen-ryan");
    expect(row("Voice").getByRole("option", { name: "Aiden" })).toBeTruthy();
    fireEvent.change(picker, { target: { value: "qwen-aiden" } });
    expect(chooseMistyVoice).toHaveBeenCalledWith("qwen-aiden");
    fireEvent.click(screen.getByRole("button", { name: "Hear this voice" }));
    expect(previewVoice).toHaveBeenCalledWith("qwen-ryan", expect.any(String));
    vi.mocked(previewVoice).mockRejectedValue("The voice model stopped");
    fireEvent.click(screen.getByRole("button", { name: "Hear this voice" }));
    expect(await screen.findByText("The voice model stopped")).toBeTruthy();
    fireEvent.change(row("Speaking rate").getByRole("combobox"), { target: { value: "1.25" } });
    expect(onSettingChange).toHaveBeenCalledWith("voice", "speaking_rate", "1.25");
  });
});

describe("listening settings", () => {
  it("picks the default sources", () => {
    show(ListeningSection, { capture_sources: "mic" });
    const sources = row("Default sources").getByRole("combobox") as HTMLSelectElement;
    expect(sources.value).toBe("mic");
    fireEvent.change(sources, { target: { value: "system" } });
    expect(onSettingChange).toHaveBeenCalledWith("voice", "capture_sources", "system");
    expect(row("Microphone").getByRole("option", { name: "System default" })).toBeTruthy();
  });
});

describe("downloaded hearing models", () => {
  it("lists models not in use, and removes one after asking", async () => {
    const remove = vi.fn(async () => undefined);
    catalog([
      model("used"),
      model("small", { disk_mb: 300 }),
      model("big-a", { disk_mb: 1500, packageKey: "big" }),
      model("big-b", { disk_mb: 1500, packageKey: "big" }),
      model("absent", { installed: false }),
    ]);
    useSpeechModels.setState({ remove } as never);
    show(VoiceModelsSection, { hearing_model: "used" });
    expect(screen.getByRole("group", { name: "Model small" })).toBeTruthy();
    expect(screen.getByText("300 MB")).toBeTruthy();
    expect(screen.getByRole("group", { name: "Model big-a, Model big-b" })).toBeTruthy();
    expect(screen.getByText("1.5 GB")).toBeTruthy();
    expect(screen.queryByRole("group", { name: "Model used" })).toBeNull();
    expect(screen.queryByRole("group", { name: "Model absent" })).toBeNull();
    const menu = screen.getByRole("button", { name: "Actions for Model small" });
    fireEvent.pointerDown(menu, { button: 0, ctrlKey: false, pointerType: "mouse" });
    fireEvent.click(await screen.findByRole("menuitem", { name: "Remove" }));
    expect(await screen.findByText("Remove Model small?")).toBeTruthy();
    fireEvent.click(screen.getByRole("button", { name: "Remove" }));
    await waitFor(() => expect(remove).toHaveBeenCalledWith("small"));
  });
});
