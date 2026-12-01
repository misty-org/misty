import { act, cleanup, render, screen } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { FramePacingOverlay } from "./FramePacingOverlay";

let frames: FrameRequestCallback[] = [];
let clock = 0;

function runFrames(count: number, gap: number) {
  for (let i = 0; i < count; i++) {
    clock += gap;
    const due = frames;
    frames = [];
    act(() => due.forEach((frame) => frame(clock)));
  }
}

beforeEach(() => {
  frames = [];
  clock = 0;
  vi.spyOn(performance, "now").mockImplementation(() => clock);
  vi.stubGlobal("requestAnimationFrame", (frame: FrameRequestCallback) => {
    frames.push(frame);
    return frames.length;
  });
  vi.stubGlobal("cancelAnimationFrame", vi.fn());
});
afterEach(() => {
  cleanup();
  vi.unstubAllGlobals();
});

const overlay = () => screen.getByRole("complementary", { name: "Frame pacing overlay" });

describe("the frame pacing overlay", () => {
  it("shows nothing while off", () => {
    const { container } = render(<FramePacingOverlay enabled={false} />);
    expect(container.textContent).toBe("");
    expect(frames).toHaveLength(0);
  });

  it("starts idle with no numbers yet", () => {
    render(<FramePacingOverlay enabled />);
    expect(overlay().textContent).toContain("Idle");
    expect(overlay().textContent).toContain("-- FPS");
    expect(overlay().textContent).toContain("-- ms");
  });

  it("reads smooth frames as idle", () => {
    render(<FramePacingOverlay enabled />);
    runFrames(40, 16);
    expect(overlay().textContent).toContain("Idle");
    expect(overlay().textContent).toMatch(/6\d FPS/);
    expect(overlay().textContent).toContain("16.0 ms");
    expect(overlay().textContent).toContain("0% slow");
  });

  it("reads a few slow frames as light, and many as heavy", () => {
    render(<FramePacingOverlay enabled />);
    runFrames(36, 19);
    expect(overlay().textContent).toContain("Light");
    runFrames(20, 50);
    expect(overlay().textContent).toContain("Heavy");
    expect(overlay().textContent).toMatch(/[1-9]\d% slow/);
  });

  it("stops measuring once it is turned off", () => {
    const { rerender } = render(<FramePacingOverlay enabled />);
    rerender(<FramePacingOverlay enabled={false} />);
    expect(cancelAnimationFrame).toHaveBeenCalled();
  });
});
