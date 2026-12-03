import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, expect, it, vi } from "vitest";

vi.mock("@/shared/platform/native_invoke", () => ({
  invoke: vi.fn(() => new Promise(() => undefined)),
}));
vi.mock("@/native/invoke", () => ({ invoke: vi.fn(() => Promise.resolve()) }));
vi.mock("./call_store", async () => {
  const { create } = await import("zustand");
  return { useCallStore: create(() => ({ audio: null as unknown })) };
});

import { useSavedInputDevice } from "@/features/voice";
import { CallAudioControls } from "./CallAudioControls";
import { useSavedCallAudio, useSavedNoiseReduction, useSavedSpeaker } from "./call_devices";
import { useCallStore } from "./call_store";

const device = (kind: MediaDeviceKind, deviceId: string, label: string) =>
  ({ kind, deviceId, label, groupId: "" }) as MediaDeviceInfo;

beforeEach(() => {
  Object.defineProperty(navigator, "mediaDevices", {
    configurable: true,
    value: {
      enumerateDevices: () =>
        Promise.resolve([
          device("audioinput", "mic-1", "Studio mic"),
          device("audiooutput", "spk-1", "Desk speakers"),
        ]),
      addEventListener: () => undefined,
      removeEventListener: () => undefined,
    },
  });
  useSavedCallAudio.setState({ value: { muted: false, deafened: false } });
  useSavedNoiseReduction.setState({ value: true });
  useSavedInputDevice.setState({ value: "" });
  useSavedSpeaker.setState({ value: "" });
  useCallStore.setState({ audio: null });
});

afterEach(() => {
  cleanup();
  Object.defineProperty(navigator, "mediaDevices", { configurable: true, value: undefined });
});

it("mutes and deafens the saved state when no call is on", () => {
  render(<CallAudioControls onVoiceSettings={vi.fn()} />);
  fireEvent.click(screen.getByRole("button", { name: "Mute" }));
  expect(useSavedCallAudio.getState().value.muted).toBe(true);
  expect(screen.getByRole("button", { name: "Unmute" })).toBeTruthy();
  fireEvent.click(screen.getByRole("button", { name: "Deafen" }));
  expect(useSavedCallAudio.getState().value.deafened).toBe(true);
  expect(screen.getByRole("button", { name: "Undeafen" })).toBeTruthy();
});

it("picks a microphone, turns off noise reduction and opens voice settings", async () => {
  const onVoiceSettings = vi.fn();
  render(<CallAudioControls onVoiceSettings={onVoiceSettings} />);
  const trigger = () => screen.getByRole("button", { name: "Microphone settings", hidden: true });
  fireEvent.keyDown(trigger(), { key: "Enter" });
  expect(
    screen.getByRole("menuitemradio", { name: "System microphone" }).getAttribute("aria-checked"),
  ).toBe("true");
  fireEvent.click(await screen.findByRole("menuitemradio", { name: "Studio mic" }));
  expect(useSavedInputDevice.getState().value).toBe("mic-1");
  fireEvent.keyDown(trigger(), { key: "Enter" });
  fireEvent.click(screen.getByRole("menuitemcheckbox", { name: "Noise reduction" }));
  expect(useSavedNoiseReduction.getState().value).toBe(false);
  cleanup();
  render(<CallAudioControls onVoiceSettings={onVoiceSettings} />);
  fireEvent.keyDown(trigger(), { key: "Enter" });
  fireEvent.click(screen.getByRole("menuitem", { name: "Voice settings" }));
  expect(onVoiceSettings).toHaveBeenCalled();
});

it("picks a speaker from the sound settings", async () => {
  render(<CallAudioControls onVoiceSettings={vi.fn()} />);
  fireEvent.keyDown(screen.getByRole("button", { name: "Sound settings" }), { key: "Enter" });
  fireEvent.click(await screen.findByRole("menuitemradio", { name: "Desk speakers" }));
  await waitFor(() => expect(useSavedSpeaker.getState().value).toBe("spk-1"));
});

it("drives the live call's audio while a call is on", () => {
  const live = {
    micOn: false,
    deafened: true,
    noiseReduction: false,
    toggleMic: vi.fn(),
    toggleDeafen: vi.fn(),
    setNoiseReduction: vi.fn(),
    activeDevice: vi.fn(() => ""),
    pickDevice: vi.fn(),
  };
  useCallStore.setState({ audio: live });
  render(<CallAudioControls onVoiceSettings={vi.fn()} quiet />);
  fireEvent.click(screen.getByRole("button", { name: "Unmute" }));
  fireEvent.click(screen.getByRole("button", { name: "Undeafen" }));
  expect(live.toggleMic).toHaveBeenCalled();
  expect(live.toggleDeafen).toHaveBeenCalled();
  expect(useSavedCallAudio.getState().value).toEqual({ muted: false, deafened: false });
});
