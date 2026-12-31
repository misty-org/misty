import { renderHook } from "@testing-library/react";
import { afterEach, expect, it, vi } from "vitest";
import { usePageGeometry } from "./usePageGeometry";

const state = vi.hoisted(() => ({
  listeners: new Map<string, (event: { payload: { id: string; resizing: boolean } }) => void>(),
  show: vi.fn(async () => undefined),
  recover: vi.fn(),
}));
vi.mock("@tauri-apps/api/event", () => ({
  listen: async (name: string, callback: Parameters<typeof state.listeners.set>[1]) => {
    state.listeners.set(name, callback);
    return () => state.listeners.delete(name);
  },
}));
vi.mock("@/shared/platform/tauri", () => ({ hasTauriInternals: () => true }));
vi.mock("@/shared/hooks/useAppZoom", () => ({ appZoomChangedEvent: "zoom" }));
vi.mock("@/features/app-windows", () => ({
  browserRuntimeResumeEvent: "resume",
  isBrowserLayoutMoving: () => false,
  onBrowserSettled: () => () => undefined,
}));
vi.mock("./browserTabs", () => ({ useBrowserTabs: { getState: () => ({}) } }));
vi.mock("./webPages", () => ({ livePage: () => null }));
vi.mock("@/features/browser/webviews/hostShown", () => ({ hostShown: () => true }));
vi.mock("@/features/browser/webviews/browserHostBounds", () => ({
  visibleBrowserBounds: () => ({ x: 10, y: 40, width: 400, height: 320 }),
}));
vi.mock("@/features/browser/webviews/browserRuntimeSync", () => ({
  requestBrowserWebviewLayoutByRuntimeId: state.recover,
}));
vi.mock("@/features/browser/webviews/browserAdoptedPages", () => ({
  showAdoptedBrowserPage: state.show,
  hideAdoptedBrowserPage: async () => undefined,
}));

afterEach(() => {
  vi.useRealTimers();
  vi.unstubAllGlobals();
});

it("leaves drag frames to AppKit and requests a fresh layout on release", () => {
  vi.useFakeTimers();
  vi.stubGlobal(
    "ResizeObserver",
    class {
      observe() {}
      disconnect() {}
    },
  );
  const ref = { current: document.createElement("div") };
  const { unmount } = renderHook(() => usePageGeometry(ref, "page-1"));
  const send = (id: string, resizing: boolean) =>
    state.listeners.get("misty://browser-live-resize")!({ payload: { id, resizing } });
  expect(state.show).toHaveBeenCalledTimes(1);
  window.dispatchEvent(new Event("resize"));
  send("page-1", true);
  send("page-2", false);
  vi.advanceTimersByTime(32);
  window.dispatchEvent(new Event("resize"));
  vi.advanceTimersByTime(32);
  expect(state.show).toHaveBeenCalledTimes(1);
  expect(state.recover).not.toHaveBeenCalled();
  send("page-1", false);
  expect(state.recover).toHaveBeenCalledWith("page-1");
  window.dispatchEvent(new Event("resize"));
  vi.advanceTimersByTime(32);
  expect(state.show).toHaveBeenCalledTimes(2);
  unmount();
});
