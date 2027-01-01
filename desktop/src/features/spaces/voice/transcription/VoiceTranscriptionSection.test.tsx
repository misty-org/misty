import { act, cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import "@app/setup/settingsSections";
import { searchSettings } from "@features/settings/components/SettingsSearchResults";
import { VoiceTranscriptionSection } from "./VoiceTranscriptionSection";
import { isLocalServer } from "@api/native/speechModels";

const host = vi.hoisted(() => ({
  status: vi.fn(),
  configure: vi.fn(),
  invoke: vi.fn(),
  open: vi.fn(),
}));
vi.mock("@api/native/invoke", () => ({ invoke: host.invoke }));
vi.mock("@features/agents/buddy", () => ({ whisperServerAPI: host }));
vi.mock("@features/settings", async () => ({
  ...(await import("@features/settings/components/DesktopSettingsUI")),
  ...(await import("@features/settings/SettingsRegistry")),
  openSettings: host.open,
}));
vi.mock("@tauri-apps/api/core", async (original) => ({
  ...(await original<Record<string, unknown>>()),
  Channel: class {
    onmessage = vi.fn();
  },
}));

const base = {
  id: "ggml-base.en",
  name: "Whisper Base",
  sizeMb: 142,
  installed: true,
  binaryAvailable: true,
};
const small = {
  id: "ggml-small.en",
  name: "Whisper Small",
  sizeMb: 466,
  installed: false,
  binaryAvailable: true,
};
const server = {
  config: {
    mode: "external",
    url: "http://127.0.0.1:8178",
    model: "whisper-1",
    language: "en",
    protocol: "auto",
  },
  cliBinaryAvailable: true,
  installedModels: [base.id],
  reachable: true,
};

beforeEach(() => {
  vi.resetAllMocks();
  host.status.mockResolvedValue(server);
  host.configure.mockImplementation(async (patch) => ({
    ...server,
    config: { ...server.config, ...patch },
  }));
  host.invoke.mockImplementation(async (command) => {
    if (command !== "voice_dictation_models") throw new Error("Unexpected write");
    return [base, small];
  });
});
afterEach(cleanup);

it("registers model and playback rows in Voice and opens the existing Buddy configuration", async () => {
  expect(searchSettings("Buddy")).toContainEqual(
    expect.objectContaining({ page: "agents-buddy", label: "Buddy" }),
  );
  expect(searchSettings("whisper-cli")).toContainEqual(
    expect.objectContaining({ page: "voice-transcription", focus: "Speech models" }),
  );
  expect(searchSettings("loopback")).toContainEqual(
    expect.objectContaining({ page: "voice-audio", focus: "Test microphone" }),
  );
  render(<VoiceTranscriptionSection />);
  fireEvent.click(await screen.findByRole("button", { name: "Buddy settings" }));
  expect(host.open).toHaveBeenCalledWith("agents-buddy", "Voice transcription");
  expect(host.status).toHaveBeenCalledExactlyOnceWith(false);
  expect(host.invoke).toHaveBeenCalledExactlyOnceWith("voice_dictation_models");
  expect(host.configure).not.toHaveBeenCalled();
});

it("only starts a reviewed transfer, ignores unrelated progress and waits for native install before Use model", async () => {
  let done: () => void = () => undefined;
  let report: (event: unknown) => void = () => undefined;
  const installed = { ...small, installed: true };
  const saved = new Promise<typeof installed>((resolve) => {
    done = () => resolve(installed);
  });
  host.invoke.mockImplementation((command, args) => {
    if (command === "voice_dictation_models") return [base, small];
    if (command !== "voice_dictation_download_model") throw new Error();
    report = args.progress.onmessage;
    return saved;
  });
  const initial = render(<VoiceTranscriptionSection />);
  const button = await screen.findByRole("button", { name: "Download Whisper Small" });
  fireEvent.click(button);
  expect(screen.getByRole("alertdialog").textContent).toContain("466 MB");
  fireEvent.click(screen.getByRole("button", { name: "Cancel" }));
  expect(host.invoke).toHaveBeenCalledTimes(1);
  fireEvent.click(button);
  fireEvent.click(
    within(screen.getByRole("alertdialog")).getByRole("button", { name: "Download" }),
  );
  await waitFor(() =>
    expect(host.invoke).toHaveBeenCalledWith(
      "voice_dictation_download_model",
      expect.objectContaining({ modelId: small.id }),
    ),
  );
  act(() => report({ modelId: base.id, downloadedBytes: 90, totalBytes: 100 }));
  expect(screen.getByRole("progressbar").getAttribute("aria-valuenow")).toBeNull();
  act(() => report({ modelId: small.id, downloadedBytes: 35, totalBytes: 100 }));
  expect(screen.getByRole("progressbar").getAttribute("aria-valuenow")).toBe("35");
  initial.unmount();
  render(<VoiceTranscriptionSection />);
  expect((await screen.findByRole("progressbar")).getAttribute("aria-valuenow")).toBe("35");
  act(() => report({ modelId: small.id, downloadedBytes: 100, totalBytes: 100 }));
  expect(screen.getByRole("progressbar").getAttribute("aria-valuenow")).toBe("99");
  host.invoke.mockResolvedValue([base, installed]);
  await act(async () => {
    done();
    await saved;
  });
  expect(await screen.findByRole("button", { name: "Use Whisper Small" })).toBeTruthy();
  expect(host.configure).not.toHaveBeenCalled();
});

it("preflights the installed model and applies one explicit local-only choice", async () => {
  render(<VoiceTranscriptionSection />);
  fireEvent.click(await screen.findByRole("button", { name: "Use Whisper Base" }));
  expect(host.configure).not.toHaveBeenCalled();
  fireEvent.click(screen.getByRole("button", { name: "Use model" }));
  expect(await screen.findByText("Selected")).toBeTruthy();
  expect(host.configure).toHaveBeenCalledExactlyOnceWith({
    mode: "cli",
    model: base.id,
    language: "en",
  });
  expect(screen.queryByRole("combobox")).toBeNull();
});

it("refuses to use a missing model", async () => {
  host.status.mockResolvedValueOnce(server).mockResolvedValue({ ...server, installedModels: [] });
  render(<VoiceTranscriptionSection />);
  fireEvent.click(await screen.findByRole("button", { name: "Use Whisper Base" }));
  fireEvent.click(screen.getByRole("button", { name: "Use model" }));
  expect((await screen.findByRole("alert")).textContent).toContain("Install whisper-cli");
  expect(host.configure).not.toHaveBeenCalled();
});

it("keeps a changed backend and refuses to write stale choices", async () => {
  host.status.mockResolvedValueOnce(server).mockResolvedValue({
    ...server,
    config: { ...server.config, url: "https://server.example.test" },
  });
  render(<VoiceTranscriptionSection />);
  fireEvent.click(await screen.findByRole("button", { name: "Use Whisper Base" }));
  fireEvent.click(screen.getByRole("button", { name: "Use model" }));
  expect((await screen.findByRole("alert")).textContent).toContain("another window");
  expect(host.configure).not.toHaveBeenCalled();
});

it("clears broken transfers and lets the user retry without showing raw host errors", async () => {
  render(<VoiceTranscriptionSection />);
  fireEvent.click(await screen.findByRole("button", { name: "Download Whisper Small" }));
  fireEvent.click(screen.getByRole("button", { name: "Download" }));
  expect((await screen.findByRole("alert")).textContent).toContain("download this model");
  expect(document.body.textContent).not.toContain("Unexpected write");
  expect(
    screen.getByRole("button", { name: "Download Whisper Small" }).hasAttribute("disabled"),
  ).toBe(false);
  expect(host.configure).not.toHaveBeenCalled();
});

it("updates a language hint without sending audio or changing any other settings", async () => {
  const old = HTMLElement.prototype.scrollIntoView;
  HTMLElement.prototype.scrollIntoView = vi.fn();
  try {
    render(<VoiceTranscriptionSection />);
    const select = await screen.findByRole("combobox", { name: "Transcription language" });
    fireEvent.keyDown(select, { key: "Enter" });
    fireEvent.keyDown(await screen.findByRole("option", { name: "French" }), { key: "Enter" });
    await waitFor(() => expect(host.configure).toHaveBeenCalledExactlyOnceWith({ language: "fr" }));
    expect(host.invoke).toHaveBeenCalledExactlyOnceWith("voice_dictation_models");
  } finally {
    HTMLElement.prototype.scrollIntoView = old;
  }
});

it("hides server probes and sensitive details for custom hosts, missing CLIs and older hosts", async () => {
  expect(isLocalServer("http://localhost:8178")).toBe(true);
  expect(isLocalServer("http://[::1]")).toBe(true);
  expect(isLocalServer("https://127.0.0.1.example.com")).toBe(false);
  expect(isLocalServer("https://127.0.0.1/?key=secret")).toBe(false);
  host.status.mockResolvedValue({
    ...server,
    cliBinaryAvailable: false,
    config: { ...server.config, url: "https://server.example.test/private" },
  });
  render(<VoiceTranscriptionSection />);
  expect(
    (await screen.findByRole("button", { name: "Use Whisper Base" })).hasAttribute("disabled"),
  ).toBe(true);
  expect(screen.queryByRole("combobox")).toBeNull();
  expect(document.body.textContent).not.toContain("server.example.test");
  host.status.mockRejectedValue(new Error("secret"));
  fireEvent.click(screen.getByRole("button", { name: "Refresh" }));
  expect(await screen.findByText(/require a Misty desktop host/)).toBeTruthy();
  expect(document.body.textContent).not.toContain("secret");
  expect(host.configure).not.toHaveBeenCalled();
});

it("selects a multilingual model with auto-detection and keeps translation a separate choice", async () => {
  const multi = { ...base, id: "ggml-base", name: "Multilingual Base", supportsTranslation: true };
  host.invoke.mockResolvedValue([multi]);
  host.status.mockResolvedValue({ ...server, installedModels: [multi.id] });
  render(<VoiceTranscriptionSection />);
  expect(screen.queryByRole("switch")).toBeNull();
  fireEvent.click(await screen.findByRole("button", { name: "Use Multilingual Base" }));
  expect(screen.getByText(/automatic language detection/)).toBeTruthy();
  fireEvent.click(
    within(screen.getByRole("alertdialog")).getByRole("button", { name: "Use model" }),
  );
  await waitFor(() =>
    expect(host.configure).toHaveBeenCalledExactlyOnceWith({
      mode: "cli",
      model: multi.id,
      language: "auto",
    }),
  );
});

it("offers translation only on a selected multilingual CLI and detects concurrent changes", async () => {
  const multi = {
    ...base,
    id: "ggml-small",
    name: "Multilingual Small",
    supportsTranslation: true,
  };
  const selected = {
    ...server,
    installedModels: [multi.id],
    config: {
      ...server.config,
      mode: "cli",
      model: multi.id,
      language: "es",
      translateDrafts: false,
    },
  };
  host.invoke.mockResolvedValue([multi]);
  host.status.mockResolvedValue(selected);
  host.configure.mockImplementation(async (patch) => ({
    ...selected,
    config: { ...selected.config, ...patch },
  }));
  render(<VoiceTranscriptionSection />);
  expect(await screen.findByRole("combobox", { name: "Transcription language" })).toBeTruthy();
  const control = screen.getByRole("switch", { name: "Translate to English" });
  fireEvent.click(control);
  await waitFor(() =>
    expect(host.configure).toHaveBeenCalledExactlyOnceWith({ translateDrafts: true }),
  );
  await waitFor(() => expect(control.getAttribute("aria-checked")).toBe("true"));
  fireEvent.click(control);
  expect((await screen.findByRole("alert")).textContent).toContain("changed in another window");
  expect(host.configure).toHaveBeenCalledTimes(1);
});

it("opts a selected local model into private previews without probing or enabling translation", async () => {
  const settings = {
    ...server,
    config: { ...server.config, mode: "cli", model: base.id, previewDrafts: false },
  };
  host.invoke.mockResolvedValue([base]);
  host.status.mockResolvedValue(settings);
  host.configure.mockImplementation(async (patch) => ({
    ...settings,
    config: { ...settings.config, ...patch },
  }));
  render(<VoiceTranscriptionSection />);
  const toggle = await screen.findByRole("switch", { name: "Preview dictation" });
  expect(toggle.getAttribute("aria-checked")).toBe("false");
  expect(host.configure).not.toHaveBeenCalled();
  fireEvent.click(toggle);
  await waitFor(() =>
    expect(host.configure).toHaveBeenCalledExactlyOnceWith({ previewDrafts: true }),
  );
  expect(host.status.mock.calls.every(([probe]) => probe === false)).toBe(true);
  await waitFor(() => expect(toggle.getAttribute("aria-checked")).toBe("true"));
  fireEvent.click(toggle);
  expect((await screen.findByRole("alert")).textContent).toContain("changed in another window");
  expect(host.configure).toHaveBeenCalledOnce();
});
it("never advertises preview support from a server profile", async () => {
  host.invoke.mockResolvedValue([base]);
  host.status.mockResolvedValue({ ...server, config: { ...server.config, previewDrafts: true } });
  render(<VoiceTranscriptionSection />);
  await screen.findByText("Speech models");
  expect(screen.queryByRole("switch", { name: "Preview dictation" })).toBeNull();
});
