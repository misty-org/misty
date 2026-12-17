import { act, cleanup, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { MicrophoneTest } from "./MicrophoneTest";

const device = vi.hoisted(() => ({
  mic: "fixture-input",
  speaker: "fixture-speaker",
  inCall: false,
  account: "first",
}));
vi.mock("@/features/settings", () => import("@/features/settings/components/DesktopSettingsUI"));
vi.mock("@/features/account", () => ({ useUserStore: () => device.account }));
vi.mock("@/features/voice/input_device", () => ({ useSavedInputDevice: () => device.mic }));
vi.mock("@/features/voice/calls/call_devices", () => ({ useSavedSpeaker: () => device.speaker }));
vi.mock("@/features/voice/calls/call_store", () => ({ useCallStore: () => device.inCall }));

const track = { stop: vi.fn(), addEventListener: vi.fn() };
const stream = { getAudioTracks: () => [track], getTracks: () => [track] };
const request = vi.fn(async () => stream);
const start = vi.fn();
const play = vi.fn(async () => undefined);
const pause = vi.fn();
const sink = vi.fn(async () => undefined);
const create = vi.fn(() => "blob:local");
const revoke = vi.fn();

class Recorder extends EventTarget {
  state = "inactive";
  mimeType = "audio/webm";
  start() {
    start();
    this.state = "recording";
  }
  stop() {
    this.state = "inactive";
    this.dispatchEvent(
      Object.assign(new Event("dataavailable"), { data: new Blob(["recording"]) }),
    );
    this.dispatchEvent(new Event("stop"));
  }
}
class Player {
  play = play;
  pause = pause;
  setSinkId = sink;
  removeAttribute = vi.fn();
}
beforeEach(() => {
  vi.clearAllMocks();
  device.inCall = false;
  device.account = "first";
  vi.stubGlobal("Audio", Player);
  vi.stubGlobal("MediaRecorder", Recorder);
  vi.stubGlobal(
    "URL",
    class extends URL {
      static createObjectURL = create;
      static revokeObjectURL = revoke;
    },
  );
  Object.defineProperty(navigator, "mediaDevices", {
    configurable: true,
    value: { getUserMedia: request },
  });
});
afterEach(() => {
  cleanup();
  vi.useRealTimers();
  vi.unstubAllGlobals();
  Object.defineProperty(navigator, "mediaDevices", { configurable: true, value: undefined });
});

const click = (name: string) => fireEvent.click(screen.getByRole("button", { name }));
it("records just the chosen microphone on user action and requires Play before local output", async () => {
  render(<MicrophoneTest />);
  expect(request).not.toHaveBeenCalled();
  await act(async () => {
    click("Record");
  });
  expect(request).toHaveBeenCalledExactlyOnceWith({
    audio: { deviceId: { exact: "fixture-input" } },
  });
  expect(start).toHaveBeenCalledOnce();
  click("Stop");
  expect(track.stop).toHaveBeenCalledOnce();
  expect(play).not.toHaveBeenCalled();
  await act(async () => {
    click("Play");
  });
  expect(sink).toHaveBeenCalledWith("fixture-speaker");
  expect(play).toHaveBeenCalledOnce();
  click("Pause");
  expect(pause).toHaveBeenCalledOnce();
  click("Discard");
  expect(revoke).toHaveBeenCalledWith("blob:local");
  expect(screen.queryByRole("button", { name: "Play" })).toBeNull();
});

it("discards after account change and stops at ten seconds", async () => {
  vi.useFakeTimers();
  const view = render(<MicrophoneTest />);
  await act(async () => {
    click("Record");
  });
  act(() => {
    vi.advanceTimersByTime(10_000);
  });
  expect(track.stop).toHaveBeenCalledOnce();
  expect(screen.getByRole("button", { name: "Play" })).toBeTruthy();
  device.account = "second";
  view.rerender(<MicrophoneTest />);
  expect(revoke).toHaveBeenCalledWith("blob:local");
  expect(play).not.toHaveBeenCalled();
});

it("rejects late permission results after cancellation and never keeps their audio", async () => {
  let admit = () => {};
  request.mockImplementationOnce(
    () =>
      new Promise((resolve) => {
        admit = () => resolve(stream);
      }),
  );
  render(<MicrophoneTest />);
  click("Record");
  click("Cancel");
  await act(async () => {
    admit();
  });
  expect(track.stop).toHaveBeenCalledOnce();
  expect(start).not.toHaveBeenCalled();
  expect(create).not.toHaveBeenCalled();
});

it("releases the microphone and disables testing if a call begins", async () => {
  const view = render(<MicrophoneTest />);
  await act(async () => {
    click("Record");
  });
  device.inCall = true;
  view.rerender(<MicrophoneTest />);
  expect(track.stop).toHaveBeenCalledOnce();
  expect(create).not.toHaveBeenCalled();
  expect(screen.getByRole("button", { name: "Record" }).hasAttribute("disabled")).toBe(true);
});

it("denied permission keeps the row usable without exposing provider details", async () => {
  request.mockRejectedValueOnce(new Error("private device name"));
  render(<MicrophoneTest />);
  click("Record");
  expect(await screen.findByRole("alert")).toBeTruthy();
  expect(document.body.textContent).not.toContain("private device name");
  expect(screen.getByRole("button", { name: "Record" }).hasAttribute("disabled")).toBe(false);
});
