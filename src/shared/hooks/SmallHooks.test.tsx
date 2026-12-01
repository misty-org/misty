import { act, cleanup, fireEvent, render, renderHook, screen } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import { chatCallItems, chatMoreItem } from "./ChatBarItems";
import { useHoverOpen } from "./use_hover_open";
import { useMinimumSpin } from "./use_minimum_spin";
import { useStableCallback } from "./use_stable_callback";

afterEach(() => {
  cleanup();
  vi.useRealTimers();
});

describe("a refresh glyph that spins long enough to be seen", () => {
  it("keeps spinning for the minimum time after a quick refresh", () => {
    vi.useFakeTimers();
    const { result } = renderHook(() => useMinimumSpin(false, 500));
    expect(result.current[0]).toBe(false);
    act(() => result.current[1]());
    expect(result.current[0]).toBe(true);
    act(() => vi.advanceTimersByTime(300));
    act(() => result.current[1]());
    act(() => vi.advanceTimersByTime(300));
    expect(result.current[0]).toBe(true);
    act(() => vi.advanceTimersByTime(250));
    expect(result.current[0]).toBe(false);
  });

  it("spins while the work runs and a little after it ends", () => {
    vi.useFakeTimers();
    const { result, rerender, unmount } = renderHook(({ active }) => useMinimumSpin(active), {
      initialProps: { active: true },
    });
    expect(result.current[0]).toBe(true);
    rerender({ active: false });
    expect(result.current[0]).toBe(true);
    act(() => vi.advanceTimersByTime(700));
    expect(result.current[0]).toBe(false);
    rerender({ active: true });
    unmount();
  });
});

function Hovered() {
  const { open, handlers } = useHoverOpen();
  return (
    <div data-testid="box" {...handlers}>
      <button type="button">Inside</button>
      {open ? "open" : "closed"}
    </div>
  );
}

describe("a card that opens while pointed at or focused", () => {
  it("opens under the pointer and closes when it leaves", () => {
    render(<Hovered />);
    const box = screen.getByTestId("box");
    fireEvent.pointerEnter(box);
    expect(box.textContent).toContain("open");
    fireEvent.pointerLeave(box);
    expect(box.textContent).toContain("closed");
  });

  it("opens for keyboard focus and closes once focus leaves it", () => {
    render(<Hovered />);
    const box = screen.getByTestId("box");
    const inside = screen.getByRole("button");
    const matches = vi.spyOn(Element.prototype, "matches").mockReturnValue(true);
    fireEvent.focus(inside);
    matches.mockRestore();
    expect(box.textContent).toContain("open");
    fireEvent.blur(inside, { relatedTarget: inside });
    expect(box.textContent).toContain("open");
    fireEvent.blur(inside, { relatedTarget: document.body });
    expect(box.textContent).toContain("closed");
  });
});

describe("a callback that stays the same while calling the latest one", () => {
  it("keeps its identity across renders and calls the newest function", () => {
    const first = vi.fn(() => 1);
    const second = vi.fn(() => 2);
    const { result, rerender } = renderHook(({ fn }) => useStableCallback(fn), {
      initialProps: { fn: first },
    });
    const stable = result.current;
    rerender({ fn: second });
    expect(result.current).toBe(stable);
    expect(result.current()).toBe(2);
    expect(first).not.toHaveBeenCalled();
  });
});

describe("a chat bar's call and more buttons", () => {
  it("offers voice and video calls, video off on its own", () => {
    expect(chatCallItems()).toEqual([]);
    const start = vi.fn();
    const [voice, video] = chatCallItems({ disabled: false, videoDisabled: true, start });
    expect(voice).toMatchObject({ label: "Voice call", disabled: false });
    expect(video).toMatchObject({ label: "Video call", disabled: true });
    voice!.onSelect!();
    video!.onSelect!();
    expect(start.mock.calls).toEqual([[false], [true]]);
  });

  it("puts the chat's other actions behind More", () => {
    expect(chatMoreItem()).toEqual([]);
    const [more] = chatMoreItem(<span>Pin</span>);
    expect(more).toMatchObject({ id: "more", label: "More" });
    render(<>{more!.render!({} as never)}</>);
    expect(screen.getByRole("button", { name: "More" })).toBeTruthy();
  });
});
