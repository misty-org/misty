import { act, cleanup, renderHook } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

const native = vi.hoisted(() => ({
  tauri: true,
  invoke: vi.fn(async (..._args: unknown[]) => undefined),
  listeners: new Map<string, (event: { payload: unknown }) => void>(),
  unlisten: vi.fn(),
}));

vi.mock("@/shared/platform/tauri", () => ({ hasTauriInternals: () => native.tauri }));
vi.mock("@tauri-apps/api/core", () => ({ invoke: native.invoke }));
vi.mock("@tauri-apps/api/event", () => ({
  listen: async (name: string, handler: (event: { payload: unknown }) => void) => {
    native.listeners.set(name, handler);
    return native.unlisten;
  },
}));

const { useNativeMaximizeButton } = await import("./use_native_maximize_button");

const realPlatform = navigator.platform;

function setPlatform(value: string) {
  Object.defineProperty(navigator, "platform", { configurable: true, value });
}

function buttonAt(rect: { left: number; top: number; width: number; height: number }) {
  const element = document.createElement("div");
  element.getBoundingClientRect = () => ({ ...rect, right: 0, bottom: 0, x: 0, y: 0 }) as DOMRect;
  return { current: element };
}

const flushFrame = () =>
  act(async () => {
    await new Promise((resolve) => requestAnimationFrame(() => resolve(undefined)));
  });

beforeEach(() => {
  native.tauri = true;
  native.invoke.mockClear();
  native.unlisten.mockClear();
  native.listeners.clear();
  setPlatform("Win32");
});
afterEach(() => {
  cleanup();
  setPlatform(realPlatform);
});

describe("the native maximize button on Windows", () => {
  it("tells Windows where the button is, scaled to the screen, and clears it when gone", async () => {
    const button = buttonAt({ left: 10, top: 2, width: 40, height: 30 });
    const { unmount } = renderHook(() => useNativeMaximizeButton(button, true, vi.fn()));
    await flushFrame();
    const scale = window.devicePixelRatio || 1;
    expect(native.invoke).toHaveBeenCalledWith("window_set_maximize_button", {
      rect: {
        x: Math.round(10 * scale),
        y: Math.round(2 * scale),
        width: Math.round(40 * scale),
        height: Math.round(30 * scale),
      },
    });
    window.dispatchEvent(new Event("resize"));
    await flushFrame();
    expect(native.invoke).toHaveBeenCalledTimes(1);
    unmount();
    expect(native.invoke).toHaveBeenLastCalledWith("window_set_maximize_button", { rect: null });
  });

  it("sends no place for a button that isn't laid out", async () => {
    const button = buttonAt({ left: 0, top: 0, width: 0, height: 0 });
    renderHook(() => useNativeMaximizeButton(button, true, vi.fn()));
    await flushFrame();
    expect(native.invoke).toHaveBeenCalledWith("window_set_maximize_button", { rect: null });
  });

  it("follows hovers and clicks from the native button", async () => {
    const onClick = vi.fn();
    const button = buttonAt({ left: 0, top: 0, width: 10, height: 10 });
    const { result, unmount } = renderHook(() => useNativeMaximizeButton(button, true, onClick));
    await act(async () => undefined);
    act(() => native.listeners.get("misty://maximize-button-hover")!({ payload: true }));
    expect(result.current).toBe(true);
    act(() => native.listeners.get("misty://maximize-button-click")!({ payload: null }));
    expect(onClick).toHaveBeenCalledTimes(1);
    act(() => native.listeners.get("misty://maximize-button-hover")!({ payload: false }));
    expect(result.current).toBe(false);
    unmount();
    await act(async () => undefined);
    expect(native.unlisten).toHaveBeenCalledTimes(2);
  });

  it("stays out of the way when off, on a Mac or in a browser", async () => {
    const button = buttonAt({ left: 0, top: 0, width: 10, height: 10 });
    renderHook(() => useNativeMaximizeButton(button, false, vi.fn()));
    setPlatform("MacIntel");
    renderHook(() => useNativeMaximizeButton(button, true, vi.fn()));
    native.tauri = false;
    setPlatform("Win32");
    renderHook(() => useNativeMaximizeButton(button, true, vi.fn()));
    await flushFrame();
    expect(native.invoke).not.toHaveBeenCalled();
    expect(native.listeners.has("misty://maximize-button-hover")).toBe(true);
  });
});
