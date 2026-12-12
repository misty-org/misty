import { cleanup, render, renderHook, screen } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import { chatCallItems, chatMoreItem } from "./ChatBarItems";
import { useStableCallback } from "./use_stable_callback";

afterEach(() => {
  cleanup();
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
