import { act, cleanup, render, screen } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { RollingStat } from "./RollingStat";

let frames: FrameRequestCallback[] = [];
const flush = () => {
  for (let round = 0; round < 4; round++)
    act(() => {
      const now = frames;
      frames = [];
      now.forEach((frame) => frame(0));
    });
};

beforeEach(() => {
  frames = [];
  vi.spyOn(window, "requestAnimationFrame").mockImplementation((callback) => {
    frames.push(callback);
    return frames.length;
  });
  vi.spyOn(window, "cancelAnimationFrame").mockImplementation(() => undefined);
});
afterEach(cleanup);

const columns = (container: HTMLElement) =>
  [...container.querySelectorAll<HTMLElement>("[style*='translateY']")].map(
    (column) => column.style.transform,
  );

describe("RollingStat", () => {
  it("names the whole number and rolls its digits into place", () => {
    const { container } = render(<RollingStat value={42.4} prefix="+" />);
    expect(screen.getByRole("img", { name: "+42" })).toBeTruthy();
    flush();
    expect(columns(container)).toEqual(["translateY(-4em)", "translateY(-2em)"]);
  });

  it("starts at zero without animating and never goes below it", () => {
    const { container, rerender } = render(<RollingStat value={-5} />);
    expect(screen.getByRole("img", { name: "0" })).toBeTruthy();
    expect(frames).toHaveLength(0);
    rerender(<RollingStat value={7} durationMs={-10} />);
    flush();
    expect(columns(container)).toEqual(["translateY(-7em)"]);
    expect(
      container.querySelector<HTMLElement>("[style*='translateY']")!.style.transitionDuration,
    ).toBe("0ms");
  });
});
