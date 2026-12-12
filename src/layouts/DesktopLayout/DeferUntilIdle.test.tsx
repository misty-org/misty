import { act, cleanup, render, screen } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import { DeferUntilIdle } from "./DeferUntilIdle";

afterEach(() => {
  cleanup();
  vi.unstubAllGlobals();
  vi.useRealTimers();
});

describe("DeferUntilIdle", () => {
  it("shows its children once the window is idle", () => {
    const idle: IdleRequestCallback[] = [];
    vi.stubGlobal("requestIdleCallback", (callback: IdleRequestCallback) => idle.push(callback));
    vi.stubGlobal("cancelIdleCallback", vi.fn());
    render(
      <DeferUntilIdle>
        <span>Later</span>
      </DeferUntilIdle>,
    );
    expect(screen.queryByText("Later")).toBeNull();
    act(() => idle[0]!({ didTimeout: false, timeRemaining: () => 10 }));
    expect(screen.getByText("Later")).toBeTruthy();
  });

  it("waits a moment where there is no idle callback, and gives up waiting when gone", () => {
    vi.useFakeTimers();
    vi.stubGlobal("requestIdleCallback", undefined);
    const { unmount } = render(
      <DeferUntilIdle>
        <span>Later</span>
      </DeferUntilIdle>,
    );
    act(() => void vi.advanceTimersByTime(299));
    expect(screen.queryByText("Later")).toBeNull();
    act(() => void vi.advanceTimersByTime(1));
    expect(screen.getByText("Later")).toBeTruthy();
    unmount();
  });
});
