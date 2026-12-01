import { act, cleanup, render } from "@testing-library/react";
import { afterEach, beforeEach, expect, it, vi } from "vitest";

const windows = vi.hoisted(() => ({
  overlayOpen: false,
  browserBlockingOverlayOpen: vi.fn(() => windows.overlayOpen),
  browserNoticeRects: vi.fn(() => [{ x: 1, y: 2, width: 3, height: 4 }]),
  reconcileBrowserOverlayState: vi.fn(),
  setBrowserNoticeRects: vi.fn(),
  setBrowserPointerGestureActive: vi.fn(),
  setBrowserWebviewsSuspended: vi.fn(),
}));
vi.mock("@/features/app-windows", () => windows);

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
  for (const fn of [
    windows.reconcileBrowserOverlayState,
    windows.setBrowserNoticeRects,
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
  render(<Overlay />);
  expect(windows.setBrowserWebviewsSuspended).toHaveBeenLastCalledWith(false, "dom-overlay");
  expect(windows.setBrowserNoticeRects).toHaveBeenLastCalledWith([
    { x: 1, y: 2, width: 3, height: 4 },
  ]);
  expect(windows.reconcileBrowserOverlayState).toHaveBeenCalled();
  windows.overlayOpen = true;
  await act(async () => {
    document.body.append(document.createElement("div"));
    await Promise.resolve();
  });
  expect(windows.setBrowserWebviewsSuspended).toHaveBeenLastCalledWith(true, "dom-overlay");
  windows.overlayOpen = false;
  await act(async () => {
    document.body.append(document.createElement("div"));
    await new Promise((resolve) => requestAnimationFrame(() => resolve(undefined)));
  });
  expect(windows.setBrowserWebviewsSuspended).toHaveBeenLastCalledWith(false, "dom-overlay");
  window.dispatchEvent(new Event("resize"));
  cleanup();
  expect(windows.setBrowserNoticeRects).toHaveBeenLastCalledWith([]);
});
