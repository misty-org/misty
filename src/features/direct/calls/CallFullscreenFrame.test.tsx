import { cleanup, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, expect, it, vi } from "vitest";

const win = vi.hoisted(() => ({ setFullscreen: vi.fn(() => Promise.resolve()) }));
vi.mock("@tauri-apps/api/window", () => ({ getCurrentWindow: () => win }));
const tauri = vi.hoisted(() => ({ on: true }));
vi.mock("@/shared/platform/tauri", () => ({ hasTauriInternals: () => tauri.on }));

import { CallFullscreenFrame } from "./CallFullscreenFrame";

afterEach(() => {
  cleanup();
  win.setFullscreen.mockClear();
  tauri.on = true;
});

it("takes the window full screen until it closes, and leaves on Escape", () => {
  const onExit = vi.fn();
  const { unmount } = render(
    <CallFullscreenFrame title="Ana" onExit={onExit}>
      <p>stage</p>
    </CallFullscreenFrame>,
  );
  expect(screen.getByText("stage")).toBeTruthy();
  expect(screen.getByText("Ana")).toBeTruthy();
  expect(win.setFullscreen).toHaveBeenCalledWith(true);
  fireEvent.keyDown(window, { key: "a" });
  expect(onExit).not.toHaveBeenCalled();
  fireEvent.keyDown(window, { key: "Escape" });
  expect(onExit).toHaveBeenCalled();
  unmount();
  expect(win.setFullscreen).toHaveBeenLastCalledWith(false);
});

it("leaves the window alone outside the app", () => {
  tauri.on = false;
  render(
    <CallFullscreenFrame title="Ana" onExit={vi.fn()}>
      <p>stage</p>
    </CallFullscreenFrame>,
  );
  expect(win.setFullscreen).not.toHaveBeenCalled();
});
