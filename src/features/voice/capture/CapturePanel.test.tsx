import { act, cleanup, fireEvent, render, screen } from "@testing-library/react";
import { NoticeViewport, TooltipProvider } from "@misty/ui";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn(async () => undefined) }));
vi.mock("@tauri-apps/api/event", () => ({ listen: vi.fn(async () => () => undefined) }));
vi.mock("./open_note", () => ({ askAboutCapturedNote: vi.fn(async () => undefined) }));

import { CaptureBarStatus } from "./CaptureBarStatus";
import { CapturePanel } from "./CapturePanel";
import { askAboutCapturedNote } from "./open_note";
import { useCaptureStore } from "./use_capture_store";

const actions = {
  stop: vi.fn(async () => undefined),
  toggleMute: vi.fn(async () => undefined),
  makeNote: vi.fn(async () => undefined),
  close: vi.fn(),
  rename: vi.fn(),
};

const turns = [
  { speaker: "You", start: 0, end: 1, text: "Shall we start?" },
  { speaker: "Speaker 1", start: 2, end: 3, text: "Yes." },
];

function show() {
  return render(
    <TooltipProvider>
      <CapturePanel />
      <CaptureBarStatus />
      <NoticeViewport />
    </TooltipProvider>,
  );
}

function set(state: Record<string, unknown>) {
  act(() => useCaptureStore.setState(state));
}

beforeEach(() => {
  Element.prototype.scrollIntoView = vi.fn();
  for (const action of Object.values(actions)) action.mockClear();
  useCaptureStore.setState({
    ...actions,
    phase: "idle",
    title: "",
    source: undefined,
    muted: false,
    turns: [],
    speakers: {},
    notes: "",
    transcriptId: undefined,
    noteId: undefined,
    notice: undefined,
  });
  vi.mocked(askAboutCapturedNote).mockClear();
});

afterEach(() => {
  cleanup();
  vi.useRealTimers();
});

describe("the capture panel", () => {
  it("shows nothing while idle", () => {
    show();
    expect(screen.queryByRole("textbox", { name: "Your notes" })).toBeNull();
    expect(screen.queryByRole("button", { name: /Recording/ })).toBeNull();
  });

  it("says why listening stopped while idle", async () => {
    show();
    set({ notice: "Listening couldn't start." });
    expect(await screen.findByText("Listening couldn't start.")).toBeTruthy();
  });

  it("listens live: mute, stop, and the recording time in the bar", async () => {
    vi.useFakeTimers();
    set({
      phase: "live",
      title: "Voice note",
      source: { kind: "mic", title: "Voice note", mic: true },
    });
    show();
    expect(screen.getByText("Listening to the microphone")).toBeTruthy();
    expect(screen.getByRole("status")).toBeTruthy();
    expect(screen.getByRole("button", { name: /Recording 0:00/ })).toBeTruthy();
    await act(async () => {
      await vi.advanceTimersByTimeAsync(65_000);
    });
    expect(screen.getByRole("button", { name: /Recording 1:05/ })).toBeTruthy();
    fireEvent.click(screen.getByRole("button", { name: "Mute microphone" }));
    expect(actions.toggleMute).toHaveBeenCalled();
    set({ muted: true });
    expect(screen.getByRole("button", { name: "Unmute microphone" })).toBeTruthy();
    fireEvent.click(screen.getByRole("button", { name: "Stop" }));
    fireEvent.click(screen.getByRole("button", { name: /Recording 1:05/ }));
    expect(actions.stop).toHaveBeenCalledTimes(2);
    set({ phase: "saving" });
    expect(screen.getByText("Saving the transcript")).toBeTruthy();
    expect(screen.queryByRole("button", { name: /Recording/ })).toBeNull();
    expect(screen.getByRole("button", { name: "Close" })).toHaveProperty("disabled", true);
  });

  it("can't mute system audio alone", () => {
    set({ phase: "live", source: { kind: "system", title: "System audio", mic: false } });
    show();
    expect(screen.getByText("Listening to system audio")).toBeTruthy();
    expect(screen.getByRole("button", { name: "Mute microphone" })).toHaveProperty(
      "disabled",
      true,
    );
  });

  it("shows the transcript, renames speakers and keeps notes", () => {
    set({
      phase: "done",
      title: "Standup",
      source: { kind: "app", title: "Zoom", mic: true },
      turns,
      speakers: { "Speaker 1": "Ana" },
      notice: "The transcript couldn't be saved.",
    });
    show();
    expect(screen.getByText("An app")).toBeTruthy();
    expect(screen.getByText("The transcript couldn't be saved.")).toBeTruthy();
    expect(screen.getByText("Yes.")).toBeTruthy();
    expect(screen.getAllByText("Ana").length).toBeGreaterThan(0);
    fireEvent.click(screen.getByRole("button", { name: "You" }));
    const name = screen.getByRole("textbox", { name: "Name for You" });
    fireEvent.change(name, { target: { value: "Me" } });
    fireEvent.keyDown(name, { key: "Enter" });
    expect(actions.rename).toHaveBeenCalledWith("You", "Me");
    fireEvent.click(screen.getByRole("button", { name: "Ana" }));
    fireEvent.keyDown(screen.getByRole("textbox", { name: "Name for Speaker 1" }), {
      key: "Escape",
    });
    expect(screen.queryByRole("textbox", { name: "Name for Speaker 1" })).toBeNull();
    fireEvent.change(screen.getByRole("textbox", { name: "Your notes" }), {
      target: { value: "Ask about the launch" },
    });
    expect(useCaptureStore.getState().notes).toBe("Ask about the launch");
    expect(screen.queryByRole("button", { name: /Turn into notes/ })).toBeNull();
    fireEvent.click(screen.getByRole("button", { name: "Close" }));
    expect(actions.close).toHaveBeenCalled();
  });

  it("turns a saved transcript into notes and asks about them", () => {
    set({ phase: "done", title: "Call", turns, transcriptId: "t1" });
    show();
    expect(screen.getByText("Transcript")).toBeTruthy();
    expect(screen.getByRole("button", { name: /Ask about it/ })).toHaveProperty("disabled", true);
    fireEvent.click(screen.getByRole("button", { name: /Turn into notes/ }));
    fireEvent.click(screen.getByRole("button", { name: "Summarize" }));
    fireEvent.click(screen.getByRole("button", { name: /Action items/ }));
    expect(actions.makeNote.mock.calls).toEqual([["notes"], ["summary"], ["actions"]]);
    set({ noteId: "n1" });
    expect(screen.getByRole("button", { name: /Redo notes/ })).toBeTruthy();
    fireEvent.click(screen.getByRole("button", { name: /Ask about it/ }));
    expect(askAboutCapturedNote).toHaveBeenCalled();
    set({ phase: "working" });
    expect(screen.getByRole("button", { name: "Summarize" })).toHaveProperty("disabled", true);
  });

  it("says it is listening before anything is heard", () => {
    set({ phase: "starting", title: "" });
    show();
    expect(screen.getAllByText("Listening").length).toBeGreaterThan(0);
    expect(screen.getByRole("button", { name: "Stop" })).toHaveProperty("disabled", true);
  });
});
