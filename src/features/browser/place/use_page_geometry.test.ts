import { renderHook } from "@testing-library/react";
import { afterEach, expect, it, vi } from "vitest";
import { usePageGeometry } from "./use_page_geometry";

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
vi.mock("@/shared/hooks/use_app_zoom", () => ({ appZoomChangedEvent: "zoom" }));
vi.mock("@/features/app-windows", () => ({
  browserRuntimeResumeEvent: "resume",
  isBrowserLayoutMoving: () => false,
  onBrowserSettled: () => () => undefined,
}));
vi.mock("./browser_tabs", () => ({ useBrowserTabs: { getState: () => ({}) } }));
vi.mock("./web_pages", () => ({ livePage: () => null }));
vi.mock("@/features/browser/webviews/host_shown", () => ({ hostShown: () => true }));
vi.mock("@/features/browser/webviews/browser_host_bounds", () => ({
  visibleBrowserBounds: () => ({ x: 10, y: 40, width: 400, height: 320 }),
}));
vi.mock("@/features/browser/webviews/browser_runtime_sync", () => ({
  requestBrowserWebviewLayoutByRuntimeId: state.recover,
}));
vi.mock("@/features/browser/webviews/browser_adopted_pages", () => ({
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
