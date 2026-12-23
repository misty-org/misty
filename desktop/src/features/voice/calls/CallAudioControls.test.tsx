import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, expect, it, vi } from "vitest";

vi.mock("@/shared/platform/native_invoke", () => ({
  invoke: vi.fn(() => new Promise(() => undefined)),
}));
vi.mock("@/native/invoke", () => ({ invoke: vi.fn(() => Promise.resolve()) }));
vi.mock("@misty/work/calls/call_store", async () => {
  const { create } = await import("zustand");
  return { useCallStore: create(() => ({ audio: null as unknown })) };
});

import { RailAudioControls } from "@misty/ui";
import { useSavedInputDevice } from "@/features/voice/input_device";
import { CallAudioControls } from "./CallAudioControls";
import {
  savedCallDevice,
  useSavedCallAudio,
  useSavedNoiseReduction,
  useSavedSpeaker,
} from "./call_devices";
import { provideCalls, type CallHome } from "@misty/work/calls/call_home";
import { useCallStore } from "@misty/work/calls/call_store";

provideCalls({
  audio: useSavedCallAudio,
  noiseReduction: useSavedNoiseReduction,
  device: savedCallDevice,
} as unknown as CallHome);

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
  render(<CallAudioControls />);
  fireEvent.click(screen.getByRole("button", { name: "Mute" }));
  expect(useSavedCallAudio.getState().value.muted).toBe(true);
  expect(screen.getByRole("button", { name: "Unmute" })).toBeTruthy();
  fireEvent.click(screen.getByRole("button", { name: "Deafen" }));
  expect(useSavedCallAudio.getState().value.deafened).toBe(true);
  expect(screen.getByRole("button", { name: "Undeafen" })).toBeTruthy();
});

it("picks a microphone and turns off noise reduction", async () => {
  render(<CallAudioControls />);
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
});

it("picks a speaker from the sound settings", async () => {
  render(<CallAudioControls />);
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
  render(<CallAudioControls quiet />);
  fireEvent.click(screen.getByRole("button", { name: "Unmute" }));
  fireEvent.click(screen.getByRole("button", { name: "Undeafen" }));
  expect(live.toggleMic).toHaveBeenCalled();
  expect(live.toggleDeafen).toHaveBeenCalled();
  expect(useSavedCallAudio.getState().value).toEqual({ muted: false, deafened: false });
});

it("toggles directly on the rail and keeps device selection on right click and Shift+F10", async () => {
  render(
    <RailAudioControls>
      <CallAudioControls quiet />
    </RailAudioControls>,
  );
  expect(screen.getAllByRole("button")).toHaveLength(2);
  fireEvent.click(screen.getByRole("button", { name: "Mute" }));
  fireEvent.click(screen.getByRole("button", { name: "Deafen" }));
  expect(useSavedCallAudio.getState().value).toEqual({ muted: true, deafened: true });
  fireEvent.contextMenu(screen.getByRole("button", { name: "Unmute" }));
  fireEvent.click(await screen.findByRole("menuitemradio", { name: "Studio mic" }));
  expect(useSavedInputDevice.getState().value).toBe("mic-1");
  fireEvent.keyDown(await screen.findByRole("button", { name: "Undeafen" }), {
    key: "F10",
    shiftKey: true,
  });
  fireEvent.click(await screen.findByRole("menuitemradio", { name: "Desk speakers" }));
  await waitFor(() => expect(useSavedSpeaker.getState().value).toBe("spk-1"));
  expect(useSavedCallAudio.getState().value).toEqual({ muted: true, deafened: true });
});

it("orders Mute before Deafen by default and flips them when reversed", () => {
  render(
    <RailAudioControls>
      <CallAudioControls quiet />
    </RailAudioControls>,
  );
  expect(screen.getAllByRole("button").map((b) => b.getAttribute("aria-label"))).toEqual([
    "Mute",
    "Deafen",
  ]);
  cleanup();
  render(
    <RailAudioControls>
      <CallAudioControls quiet reverse />
    </RailAudioControls>,
  );
  expect(screen.getAllByRole("button").map((b) => b.getAttribute("aria-label"))).toEqual([
    "Deafen",
    "Mute",
  ]);
});
