import { renderHook } from "@testing-library/react";
import { afterEach, expect, it, vi } from "vitest";

const shortcuts = vi.hoisted(() => ({
  handlers: new Map<
    string,
    { run: (invocation: { event: KeyboardEvent }) => unknown; on: boolean }
  >(),
}));
vi.mock("@features/settings/shortcuts", () => ({
  useShortcutHandler: (
    id: string,
    run: (invocation: { event: KeyboardEvent }) => unknown,
    on: boolean,
  ) => {
    shortcuts.handlers.set(id, { run, on });
  },
}));
const store = vi.hoisted(() => ({
  mic: null as null | { on: boolean; set: ReturnType<typeof vi.fn> },
}));
vi.mock("@misty/live/calls/callStore", () => ({ useCallStore: { getState: () => store } }));

import { useCallShortcuts } from "./useCallShortcuts";
import type { CallControls } from "@misty/live/calls/callTypes";

const controls = (micOn = false) =>
  ({
    micOn,
    toggleMic: vi.fn(),
    toggleCamera: vi.fn(),
    toggleHand: vi.fn(),
  }) as unknown as CallControls;

const press = (id: string, key = " ") =>
  shortcuts.handlers.get(id)!.run({ event: new KeyboardEvent("keydown", { key }) });

afterEach(() => {
  shortcuts.handlers.clear();
  store.mic = null;
});

it("turns the call's controls on and off from their shortcuts while live", () => {
  const live = controls();
  renderHook(() => useCallShortcuts(live, true));
  press("call.toggle_mic");
  press("call.toggle_camera");
  press("call.raise_hand");
  expect(live.toggleMic).toHaveBeenCalled();
  expect(live.toggleCamera).toHaveBeenCalled();
  expect(live.toggleHand).toHaveBeenCalled();
  expect(shortcuts.handlers.get("call.toggle_mic")!.on).toBe(true);
});

it("opens the microphone while push to talk is held, until that key comes up", () => {
  store.mic = { on: false, set: vi.fn() };
  renderHook(() => useCallShortcuts(controls(), true));
  press("call.push_to_talk", "v");
  press("call.push_to_talk", "v");
  expect(store.mic.set).toHaveBeenCalledTimes(1);
  expect(store.mic.set).toHaveBeenLastCalledWith(true);
  window.dispatchEvent(new KeyboardEvent("keyup", { key: "x" }));
  expect(store.mic.set).toHaveBeenCalledTimes(1);
  window.dispatchEvent(new KeyboardEvent("keyup", { key: "v" }));
  expect(store.mic.set).toHaveBeenLastCalledWith(false);
});

it("lets go of push to talk when the window loses focus or the call view goes", () => {
  store.mic = { on: false, set: vi.fn() };
  const { unmount } = renderHook(() => useCallShortcuts(controls(), true));
  press("call.push_to_talk");
  window.dispatchEvent(new Event("blur"));
  expect(store.mic.set).toHaveBeenLastCalledWith(false);
  press("call.push_to_talk");
  unmount();
  expect(store.mic.set).toHaveBeenCalledTimes(4);
});

it("does nothing for push to talk while the microphone is on, and passes without a call", () => {
  store.mic = { on: true, set: vi.fn() };
  renderHook(() => useCallShortcuts(controls(true), true));
  expect(press("call.push_to_talk")).toBeUndefined();
  expect(store.mic.set).not.toHaveBeenCalled();
  shortcuts.handlers.clear();
  store.mic = null;
  renderHook(() => useCallShortcuts(controls(), true));
  expect(press("call.push_to_talk")).toBe(false);
});
