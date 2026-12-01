import { renderHook, waitFor } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";

const host = vi.hoisted(() => {
  const listeners = new Map<string, Set<(event: { payload: unknown }) => void>>();
  const commands: Record<string, (args?: Record<string, unknown>) => unknown> = {};
  return {
    native: true,
    listeners,
    commands,
    emit(name: string, payload: unknown) {
      for (const listener of listeners.get(name) ?? []) listener({ payload });
    },
  };
});

vi.mock("@/shared/platform/tauri", () => ({
  hasTauriInternals: () => host.native,
  safeTauriAssetUrl: (path: string) => path,
}));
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

import { invoke } from "@tauri-apps/api/core";
import { SPEECH_CHANGED } from "./speech";
import {
  modelVoices,
  useVoiceModel,
  useVoices,
  voiceModelState,
  warmVoiceModel,
} from "./voice_model";

const invoked = vi.mocked(invoke);
const ryan = { key: "qwen-ryan", name: "Ryan", gender: "male", language: "en" };
const vivian = { key: "qwen-vivian", name: "Vivian", gender: "female", language: "zh" };

beforeEach(() => {
  host.native = true;
  invoked.mockClear();
  host.listeners.clear();
  for (const key of Object.keys(host.commands)) delete host.commands[key];
});

describe("the voice model", () => {
  it("says it doesn't run outside the app or when it can't ask", async () => {
    host.native = false;
    expect(await voiceModelState()).toEqual({ runsHere: false, installed: false });
    await warmVoiceModel();
    expect(invoked).not.toHaveBeenCalled();
    host.native = true;
    expect(await voiceModelState()).toEqual({ runsHere: false, installed: false });
    host.commands.voice_model_state = () => ({ runsHere: true, installed: true });
    expect(await voiceModelState()).toEqual({ runsHere: true, installed: true });
    host.commands.voice_model_warm = () => undefined;
    await warmVoiceModel();
    expect(invoked).toHaveBeenCalledWith("voice_model_warm", undefined);
  });

  it("follows the model being installed and forgets its voices then", async () => {
    let installed = false;
    host.commands.voice_model_state = () => ({ runsHere: true, installed });
    let voices = [ryan];
    host.commands.voice_model_voices = () => voices;
    const { result, unmount } = renderHook(() => useVoiceModel());
    await waitFor(() => expect(result.current).toEqual({ runsHere: true, installed: false }));
    installed = true;
    window.dispatchEvent(new CustomEvent(SPEECH_CHANGED));
    await waitFor(() => expect(result.current?.installed).toBe(true));
    expect(await modelVoices()).toEqual([ryan]);
    voices = [ryan, vivian];
    expect(await modelVoices()).toEqual([ryan]);
    installed = false;
    await waitFor(() => expect(host.listeners.get("misty://models-changed")?.size).toBe(1));
    host.emit("misty://models-changed", {});
    await waitFor(() => expect(result.current?.installed).toBe(false));
    expect(await modelVoices()).toEqual([ryan, vivian]);
    unmount();
    await waitFor(() => expect(host.listeners.get("misty://models-changed")?.size).toBe(0));
  });
});

describe("the voices to pick from", () => {
  it("asks only once the model is ready, and tries again after a failure", async () => {
    const { result: forget, unmount: stop } = renderHook(() => useVoiceModel());
    host.commands.voice_model_state = () => ({ runsHere: true, installed: true });
    await waitFor(() => expect(host.listeners.get("misty://models-changed")?.size).toBe(1));
    host.emit("misty://models-changed", {});
    await waitFor(() => expect(forget.current?.installed).toBe(true));
    stop();
    let fail = true;
    host.commands.voice_model_voices = () => {
      if (fail) throw new Error("helper crashed");
      return [vivian];
    };
    const { result, rerender } = renderHook(({ ready }) => useVoices(ready), {
      initialProps: { ready: false },
    });
    expect(result.current.voices).toBeNull();
    expect(invoked.mock.calls.some(([name]) => name === "voice_model_voices")).toBe(false);
    rerender({ ready: true });
    await waitFor(() => expect(result.current.error).toBe("helper crashed"));
    fail = false;
    result.current.retry();
    await waitFor(() => expect(result.current.voices).toEqual([vivian]));
    expect(result.current.error).toBeNull();
  });

  it("shows a failure that isn't an error object as it is", async () => {
    const { unmount: stop } = renderHook(() => useVoiceModel());
    host.commands.voice_model_state = () => ({ runsHere: true, installed: true });
    await waitFor(() => expect(host.listeners.get("misty://models-changed")?.size).toBe(1));
    host.emit("misty://models-changed", {});
    stop();
    host.commands.voice_model_voices = () => {
      throw "busy";
    };
    const { result } = renderHook(() => useVoices(true));
    await waitFor(() => expect(result.current.error).toBe("busy"));
  });
});
