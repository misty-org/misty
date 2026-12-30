import { act, cleanup, render } from "@testing-library/react";
import { afterEach, beforeEach, expect, it, vi } from "vitest";

const windows = vi.hoisted(() => ({
  overlayOpen: false,
  browserBlockingOverlayOpen: vi.fn(() => windows.overlayOpen),
  noticeShown: false,
  browserNoticeShown: vi.fn(() => windows.noticeShown),
  reconcileBrowserOverlayState: vi.fn(),
  setBrowserPointerGestureActive: vi.fn(),
  setBrowserWebviewsSuspended: vi.fn(),
}));
vi.mock("@/features/app-windows", async (original) => ({
  ...(await original<object>()),
  ...windows,
}));

import { useBrowserOverlaySuspension, useBrowserPointerSuspension } from "./use_browser_suspension";

function Pointer() {
  useBrowserPointerSuspension();
  return null;
}

function Overlay() {
  useBrowserOverlaySuspension();
  return null;
}

beforeEach(() => {
  windows.overlayOpen = false;
  windows.noticeShown = false;
  for (const fn of [
    windows.reconcileBrowserOverlayState,
    windows.setBrowserPointerGestureActive,
    windows.setBrowserWebviewsSuspended,
  ])
    fn.mockReset();
});

afterEach(cleanup);

it("tells the pages when a pointer gesture starts and ends", () => {
  render(<Pointer />);
  window.dispatchEvent(new Event("pointerdown"));
  expect(windows.setBrowserPointerGestureActive).toHaveBeenLastCalledWith(true);
  window.dispatchEvent(new MouseEvent("pointermove", { buttons: 1 }));
  expect(windows.setBrowserPointerGestureActive).toHaveBeenLastCalledWith(true);
  window.dispatchEvent(new MouseEvent("pointermove", { buttons: 0 }));
  expect(windows.setBrowserPointerGestureActive).toHaveBeenLastCalledWith(false);
  window.dispatchEvent(new Event("pointerdown"));
  window.dispatchEvent(new Event("blur"));
  expect(windows.setBrowserPointerGestureActive).toHaveBeenLastCalledWith(false);
  window.dispatchEvent(new Event("focus"));
  expect(windows.reconcileBrowserOverlayState).toHaveBeenCalled();
});

it("suspends the pages while something is dragged into a new order", () => {
  render(<Pointer />);
  window.dispatchEvent(new CustomEvent("misty:pointer-reorder", { detail: true }));
  expect(windows.setBrowserWebviewsSuspended).toHaveBeenLastCalledWith(true, "pointer-reorder");
  cleanup();
  expect(windows.setBrowserWebviewsSuspended).toHaveBeenLastCalledWith(false, "pointer-reorder");
  expect(windows.setBrowserPointerGestureActive).toHaveBeenLastCalledWith(false);
  window.dispatchEvent(new Event("pointerdown"));
  expect(windows.setBrowserPointerGestureActive).toHaveBeenLastCalledWith(false);
});

it("drops the pages beneath the window while an overlay is open", async () => {
  windows.noticeShown = true;
  render(<Overlay />);
  expect(windows.setBrowserWebviewsSuspended).toHaveBeenCalledWith(false, "dom-overlay");
  expect(windows.setBrowserWebviewsSuspended).toHaveBeenCalledWith(true, "browser-notice");
  expect(windows.reconcileBrowserOverlayState).toHaveBeenCalled();
  windows.overlayOpen = true;
  await act(async () => {
    document.body.append(document.createElement("div"));
    await Promise.resolve();
  });
  expect(windows.setBrowserWebviewsSuspended).toHaveBeenCalledWith(true, "dom-overlay");
  windows.overlayOpen = false;
  await act(async () => {
    document.body.append(document.createElement("div"));
    await new Promise((resolve) => requestAnimationFrame(() => resolve(undefined)));
  });
  expect(
    windows.setBrowserWebviewsSuspended.mock.calls
      .filter((call) => call[1] === "dom-overlay")
      .at(-1),
  ).toEqual([false, "dom-overlay"]);
  window.dispatchEvent(new Event("resize"));
  cleanup();
  expect(windows.setBrowserWebviewsSuspended).toHaveBeenLastCalledWith(false, "browser-notice");
});
