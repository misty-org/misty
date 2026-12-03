import { renderHook, waitFor } from "@testing-library/react";
import { afterEach, expect, it, vi } from "vitest";

vi.mock("@/shared/platform/native_invoke", () => ({
  invoke: vi.fn(() => new Promise(() => undefined)),
}));
const native = vi.hoisted(() => ({ invoke: vi.fn(() => Promise.resolve()) }));
vi.mock("@/native/invoke", () => native);
const tauri = vi.hoisted(() => ({ on: true }));
vi.mock("@/shared/platform/tauri", () => ({ hasTauriInternals: () => tauri.on }));
vi.mock("@/shared/platform/desktop_os", () => ({ microphoneSettingsHint: () => "Allow it." }));

import {
  canPickSpeaker,
  microphoneFailure,
  rememberSpeaker,
  savedSpeakerName,
  useCallDevices,
  useSavedSpeaker,
  watchSpeakerForSpeech,
} from "./call_devices";

const device = (kind: MediaDeviceKind, deviceId: string, label = "") =>
  ({ kind, deviceId, label, groupId: "" }) as MediaDeviceInfo;

function media(lists: MediaDeviceInfo[][]) {
  const listeners = new Set<() => void>();
  const stop = vi.fn();
  const mediaDevices = {
    enumerateDevices: vi.fn(() => Promise.resolve(lists.length > 1 ? lists.shift()! : lists[0])),
    getUserMedia: vi.fn(() => Promise.resolve({ getTracks: () => [{ stop }] })),
    addEventListener: vi.fn((_: string, fn: () => void) => listeners.add(fn)),
    removeEventListener: vi.fn((_: string, fn: () => void) => listeners.delete(fn)),
  };
  Object.defineProperty(navigator, "mediaDevices", { configurable: true, value: mediaDevices });
  return { mediaDevices, listeners, stop };
}

afterEach(() => {
  Object.defineProperty(navigator, "mediaDevices", { configurable: true, value: undefined });
  useSavedSpeaker.setState({ value: "" });
  savedSpeakerName.setState({ value: "" });
  native.invoke.mockClear();
  tauri.on = true;
  vi.spyOn(console, "warn").mockImplementation(() => undefined);
});

it("lists a kind's devices, naming the unnamed and leaving out the default", async () => {
  const { listeners } = media([
    [
      device("videoinput", "default", "Default"),
      device("videoinput", "cam-1", " FaceTime "),
      device("videoinput", "cam-2"),
      device("audioinput", "mic-1", "Mic"),
    ],
  ]);
  const { result, unmount } = renderHook(() => useCallDevices("videoinput"));
  await waitFor(() =>
    expect(result.current).toEqual([
      { deviceId: "cam-1", label: "FaceTime" },
      { deviceId: "cam-2", label: "Camera 2" },
    ]),
  );
  expect(listeners.size).toBe(1);
  unmount();
  expect(listeners.size).toBe(0);
});

it("asks for the microphone once when audio devices are hidden until allowed", async () => {
  const { mediaDevices, stop } = media([
    [device("audioinput", "", "")],
    [device("audioinput", "mic-1", "Studio")],
  ]);
  const { result } = renderHook(() => useCallDevices("audioinput"));
  await waitFor(() => expect(result.current).toEqual([{ deviceId: "mic-1", label: "Studio" }]));
  expect(mediaDevices.getUserMedia).toHaveBeenCalledWith({ audio: true });
  expect(stop).toHaveBeenCalled();
});

it("lists nothing when the devices can't be read, and again when they change", async () => {
  const { mediaDevices, listeners } = media([[device("audiooutput", "spk-1", "Speakers")]]);
  const { result } = renderHook(() => useCallDevices("audiooutput"));
  await waitFor(() => expect(result.current).toHaveLength(1));
  mediaDevices.enumerateDevices.mockRejectedValueOnce(new Error("gone"));
  for (const listener of listeners) listener();
  await waitFor(() => expect(result.current).toEqual([]));
});

it("lists nothing without media devices", () => {
  const { result } = renderHook(() => useCallDevices("audioinput"));
  expect(result.current).toEqual([]);
});

it("remembers a speaker with its name", async () => {
  media([[device("audiooutput", "spk-1", " Desk speakers ")]]);
  await rememberSpeaker("spk-1");
  expect(useSavedSpeaker.getState().value).toBe("spk-1");
  expect(savedSpeakerName.getState().value).toBe("Desk speakers");
  await rememberSpeaker("");
  expect(savedSpeakerName.getState().value).toBe("");
});

it("remembers a speaker without a name when devices can't be read", async () => {
  const { mediaDevices } = media([[]]);
  mediaDevices.enumerateDevices.mockRejectedValueOnce(new Error("no"));
  await rememberSpeaker("spk-2");
  expect(useSavedSpeaker.getState().value).toBe("spk-2");
  expect(savedSpeakerName.getState().value).toBe("");
});

it("tells speech which speaker to use, and again when it changes", () => {
  savedSpeakerName.setState({ value: "Desk" });
  const stop = watchSpeakerForSpeech();
  expect(native.invoke).toHaveBeenCalledWith("speech_output_device", { name: "Desk" });
  savedSpeakerName.setState({ value: "" });
  expect(native.invoke).toHaveBeenLastCalledWith("speech_output_device", { name: null });
  stop();
  savedSpeakerName.setState({ value: "Other" });
  expect(native.invoke).toHaveBeenCalledTimes(2);
});

it("doesn't watch the speaker outside the app", () => {
  tauri.on = false;
  watchSpeakerForSpeech()();
  expect(native.invoke).not.toHaveBeenCalled();
});

it("explains why the microphone failed", () => {
  const named = (name: string) => Object.assign(new Error("x"), { name });
  expect(microphoneFailure(named("NotAllowedError"), "fallback")).toBe(
    "Misty isn’t allowed to use the microphone. Allow it.",
  );
  expect(microphoneFailure(named("NotFoundError"), "fallback")).toBe("No microphone was found.");
  expect(microphoneFailure(named("OverconstrainedError"), "fallback")).toBe(
    "No microphone was found.",
  );
  expect(microphoneFailure(named("NotReadableError"), "fallback")).toMatch(/Another app/);
  expect(microphoneFailure("odd", "fallback")).toBe("fallback");
});

it("can pick a speaker only where media elements can", () => {
  const proto = HTMLMediaElement.prototype as unknown as Record<string, unknown>;
  expect(canPickSpeaker()).toBe(false);
  proto.setSinkId = () => undefined;
  expect(canPickSpeaker()).toBe(true);
  delete proto.setSinkId;
});
