import { act, cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { useRef, useState } from "react";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { deferred } from "@/tests/mocks/deferred";
import { DraftDictation } from "./DraftDictation";
import { ComposerDictationPreview } from "@misty-ui/desktop";

const api = vi.hoisted(() => ({
  invoke: vi.fn(),
  status: vi.fn(),
  report: vi.fn(),
  handler: vi.fn(),
}));
vi.mock("@api/client/session", () => ({ apiSessionInvalidEvent: "test-invalidate" }));
vi.mock("@tauri-apps/api/core", () => ({ Channel: class {} }));
vi.mock("@app/windows", () => ({ onSpaceWindowSwitch: () => () => {} }));
vi.mock("@features/settings/shortcuts", () => ({
  useShortcutLabel: () => "Cmd+Shift+U",
  useShortcutHandler: (_: string, handler: typeof api.handler) => {
    api.handler = handler;
  },
}));
vi.mock("@features/agents/buddy", () => ({ whisperServerAPI: { status: api.status } }));
vi.mock("@api/native/invoke", () => ({ invoke: api.invoke }));

const done = { provider: "local-whisper", transcript: "new words" };
function Editor({
  scope = "a",
  onVoiceNote,
}: {
  scope?: string;
  onVoiceNote?: (file: File) => void;
}) {
  const ref = useRef<HTMLTextAreaElement>(null);
  const [draft, setDraft] = useState("my draft");
  const [preview, setPreview] = useState<string>();
  return (
    <div data-slot="message-composer">
      <ComposerDictationPreview text={preview ?? ""} />
      <button disabled={preview !== undefined}>Send</button>
      <textarea ref={ref} value={draft} onChange={(e) => setDraft(e.target.value)} />
      <DraftDictation
        key={scope}
        onPreview={setPreview}
        textarea={ref}
        setDraft={setDraft}
        reportError={api.report}
        onVoiceNote={onVoiceNote}
      />
    </div>
  );
}
const field = () => screen.getByRole<HTMLTextAreaElement>("textbox");
const button = () => screen.getByRole("button", { name: "Dictate on this computer" });
const finish = () => screen.findByRole("button", { name: "Finish dictation" });
const press = (repeat = false) => {
  const input = field();
  input.focus();
  input.addEventListener("keydown", (event) => api.handler({ event }), { once: true });
  fireEvent.keyDown(input, { code: "KeyU", key: "U", repeat, metaKey: true, shiftKey: true });
};

beforeEach(() => {
  api.invoke
    .mockReset()
    .mockImplementation(async (name) => (name === "voice_dictation_stop" ? done : {}));
  api.report.mockReset();
  api.status.mockReset().mockResolvedValue({
    cliBinaryAvailable: true,
    installedModels: ["base", "small"],
    config: { mode: "cli", model: "small" },
  });
});
afterEach(() => {
  cleanup();
  vi.restoreAllMocks();
});

it("dictates into the original selection, never submits and requires local transcription", async () => {
  render(<Editor />);
  field().setSelectionRange(3, 8);
  fireEvent.click(button());
  fireEvent.click(await finish());
  await waitFor(() => expect(field().value).toBe("my new words"));
  expect(api.status).toHaveBeenCalledWith(false);
  expect(api.invoke).toHaveBeenLastCalledWith("voice_dictation_stop", {
    options: { mode: "local", modelId: "small", language: "en", includeAudio: false },
  });
  expect(api.invoke).toHaveBeenCalledTimes(2);
});

it("attaches the recording only when the person asked for it", async () => {
  const note = vi.fn();
  api.invoke.mockImplementation(async (name) =>
    name === "voice_dictation_stop" ? { ...done, audioWavBase64: btoa("RIFF") } : {},
  );
  render(<Editor onVoiceNote={note} />);
  fireEvent.click(button());
  fireEvent.click(await finish());
  await waitFor(() => expect(field().value).toContain("new words"));
  expect(api.invoke).toHaveBeenLastCalledWith("voice_dictation_stop", {
    options: { mode: "local", modelId: "small", language: "en", includeAudio: true },
  });
  const file = note.mock.calls[0]![0] as File;
  expect(file.type).toBe("audio/wav");
  expect(file.size).toBe(4);
});

it("finishes a held chord on a modifier release even if macOS omits the U keyup", async () => {
  render(<Editor />);
  const time = vi.spyOn(performance, "now").mockReturnValue(100);
  press();
  await finish();
  time.mockReturnValue(401);
  fireEvent.keyUp(window, { key: "Meta" });
  await waitFor(() => expect(field().value).toContain("new words"));
});

it("keeps a tap recording until the next tap and ignores repeats", async () => {
  render(<Editor />);
  vi.spyOn(performance, "now").mockReturnValue(10);
  press();
  fireEvent.keyUp(window, { code: "KeyU", key: "U" });
  await finish();
  press(true);
  expect(api.invoke).toHaveBeenCalledTimes(1);
  press();
  await waitFor(() => expect(field().value).toContain("new words"));
});

it.each(["Escape", "blur", "invalid", "change thread"])("discards on %s", async (action) => {
  const view = render(<Editor />);
  fireEvent.click(button());
  await finish();
  if (action === "Escape") fireEvent.keyDown(field(), { key: "Escape" });
  if (action === "blur") fireEvent.blur(window);
  if (action === "invalid") fireEvent(window, new Event("test-invalidate"));
  if (action === "change thread") view.rerender(<Editor scope="b" />);
  await waitFor(() =>
    expect(api.invoke).toHaveBeenLastCalledWith("voice_dictation_stop", {
      options: expect.objectContaining({ mode: "discard", includeAudio: false }),
    }),
  );
  expect(field().value).toBe("my draft");
});

it("never opens the microphone if local transcription is unavailable", async () => {
  api.status.mockResolvedValue({ cliBinaryAvailable: false, installedModels: [], config: {} });
  render(<Editor />);
  fireEvent.click(button());
  await waitFor(() =>
    expect(api.report).toHaveBeenCalledWith(expect.stringContaining("whisper-cli")),
  );
  expect(api.invoke).not.toHaveBeenCalled();
});

it("stops capture if the original editor disappeared during the permission prompt", async () => {
  const pending = deferred<void>();
  api.invoke.mockReturnValueOnce(pending.promise);
  const view = render(<Editor />);
  fireEvent.click(button());
  await waitFor(() => expect(api.invoke).toHaveBeenCalledTimes(1));
  view.unmount();
  await act(async () => pending.resolve());
  expect(api.invoke).toHaveBeenLastCalledWith("voice_dictation_stop", {
    options: expect.objectContaining({ mode: "discard" }),
  });
});

it("ignores a late result even if another thread has the same draft text", async () => {
  const pending = deferred<typeof done>();
  const view = render(<Editor />);
  fireEvent.click(button());
  await finish();
  api.invoke.mockReturnValueOnce(pending.promise);
  fireEvent.click(await finish());
  await waitFor(() => expect(api.invoke).toHaveBeenCalledTimes(2));
  view.rerender(<Editor scope="b" />);
  await act(async () => pending.resolve(done));
  expect(field().value).toBe("my draft");
});

it("keeps edits made while dictating", async () => {
  render(<Editor />);
  fireEvent.click(button());
  const stop = await finish();
  fireEvent.change(field(), { target: { value: "edited" } });
  fireEvent.click(stop);
  await waitFor(() => expect(api.report).toHaveBeenCalled());
  expect(field().value).toBe("edited");
});

it.each([
  ["cli", "ggml-base", "fr", true, { language: "fr", translateToEnglish: true }],
  ["cli", "ggml-small", "auto", false, { language: "auto" }],
  ["cli", "ggml-small.en", "fr", true, { language: "en" }],
  ["external", "ggml-base", "de", true, { language: "auto" }],
  ["cli", "ggml-small", "unsupported", false, { language: "auto" }],
] as const)(
  "uses the chosen local language for %s %s %s without uploading audio",
  async (mode, model, language, translateDrafts, expected) => {
    api.status.mockResolvedValue({
      cliBinaryAvailable: true,
      installedModels: [model],
      config: { mode, model, language, translateDrafts },
    });
    render(<Editor />);
    fireEvent.click(button());
    fireEvent.click(await finish());
    await waitFor(() =>
      expect(api.invoke).toHaveBeenLastCalledWith("voice_dictation_stop", {
        options: { mode: "local", modelId: model, ...expected, includeAudio: false },
      }),
    );
  },
);

const localPreview = {
  mode: "cli",
  model: "ggml-base",
  language: "fr",
  translateDrafts: true,
  previewDrafts: true,
};
function setupPreview(config = localPreview) {
  api.status.mockResolvedValue({
    cliBinaryAvailable: true,
    installedModels: ["ggml-base"],
    config,
  });
  const view = render(<Editor />);
  field().setSelectionRange(3, 8);
  fireEvent.click(button());
  return view;
}

it("renders ordered provisional speech separately and inserts only the final local result", async () => {
  setupPreview();
  const send = screen.getByRole<HTMLButtonElement>("button", { name: "Send" });
  expect(send.disabled).toBe(true);
  const submit = await finish();
  const [name, { preview, previewOptions }] = api.invoke.mock.calls[0];
  expect(name).toBe("voice_dictation_start");
  expect(previewOptions).toEqual({
    mode: "local",
    previewId: expect.any(String),
    modelId: "ggml-base",
    language: "fr",
    includeAudio: false,
    translateToEnglish: true,
  });
  const sessionId = previewOptions.previewId;
  act(() => {
    preview.onmessage({ sessionId, revision: 1, text: "early words" });
    preview.onmessage({ sessionId, revision: 3, text: "corrected interim" });
    preview.onmessage({ sessionId, revision: 2, text: "old words" });
    preview.onmessage({ sessionId: "other", revision: 4, text: "another editor" });
  });
  expect(screen.getByText("corrected interim")).toBeTruthy();
  expect(send.disabled).toBe(true);
  expect(field().value).toBe("my draft");
  expect(api.invoke).toHaveBeenCalledOnce();
  fireEvent.click(submit);
  await waitFor(() => expect(field().value).toBe("my new words"));
  await waitFor(() => expect(send.disabled).toBe(false));
  expect(api.invoke).toHaveBeenLastCalledWith("voice_dictation_stop", { options: previewOptions });
  act(() => preview.onmessage({ sessionId, revision: 5, text: "stale" }));
  expect(screen.queryByText("corrected interim")).toBeNull();
  expect(screen.queryByText("stale")).toBeNull();
  expect(api.invoke).toHaveBeenCalledTimes(2);
});

it.each([
  ["external", { ...localPreview, mode: "external" }],
  ["different model", { ...localPreview, model: "ggml-small" }],
  ["disabled", { ...localPreview, previewDrafts: false }],
] as const)("uses final-only dictation when preview is %s", async (_, config) => {
  setupPreview(config);
  const submit = await finish();
  expect(api.invoke.mock.calls[0][1]).not.toHaveProperty("preview");
  fireEvent.click(submit);
  await waitFor(() => expect(field().value).toBe("my new words"));
});

it.each(["edit", "blur", "outside editor", "thread", "cancel", "invalid"])(
  "clears only its own tentative text on %s and rejects a stale callback",
  async (change) => {
    const view = setupPreview();
    await finish();
    const {
      preview,
      previewOptions: { previewId },
    } = api.invoke.mock.calls[0][1];
    const update = (revision: number) =>
      preview.onmessage({ sessionId: previewId, revision, text: "transient" });
    act(() => update(1));
    expect(screen.getByText("transient")).toBeTruthy();
    if (change === "edit") fireEvent.input(field(), { target: { value: "typed manually" } });
    if (change === "blur") fireEvent.blur(window);
    if (change === "outside editor") fireEvent.focusIn(document.body);
    if (change === "thread") view.rerender(<Editor scope="another" />);
    if (change === "cancel")
      fireEvent.click(screen.getByRole("button", { name: "Cancel dictation" }));
    if (change === "invalid") fireEvent(window, new Event("test-invalidate"));
    await waitFor(() =>
      expect(api.invoke).toHaveBeenLastCalledWith("voice_dictation_stop", {
        options: expect.objectContaining({ mode: "discard", previewId }),
      }),
    );
    act(() => update(2));
    expect(screen.queryByText("transient")).toBeNull();
    expect(field().value).toBe(change === "edit" ? "typed manually" : "my draft");
  },
);

it("sends an immediate scoped discard while model verification is pending", async () => {
  const deferredStart = deferred<void>();
  api.invoke.mockReturnValueOnce(deferredStart.promise);
  const view = setupPreview();
  await waitFor(() => expect(api.invoke).toHaveBeenCalledOnce());
  const {
    previewOptions: { previewId },
  } = api.invoke.mock.calls[0][1];
  view.unmount();
  expect(api.invoke).toHaveBeenLastCalledWith("voice_dictation_stop", {
    options: { mode: "discard", previewId },
  });
  await act(async () => deferredStart.resolve());
});

it("cancels the running final pass and cannot insert a late result", async () => {
  setupPreview();
  const submit = await finish();
  const {
    previewOptions: { previewId },
  } = api.invoke.mock.calls[0][1];
  const pending = deferred<typeof done>();
  api.invoke.mockReturnValueOnce(pending.promise);
  fireEvent.click(submit);
  await waitFor(() => expect(api.invoke).toHaveBeenCalledTimes(2));
  fireEvent.keyDown(field(), { key: "Escape" });
  expect(api.invoke).toHaveBeenLastCalledWith("voice_dictation_stop", {
    options: { mode: "discard", previewId },
  });
  await act(async () => pending.resolve(done));
  expect(field().value).toBe("my draft");
});
