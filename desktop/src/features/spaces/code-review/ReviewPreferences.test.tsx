import { Textarea } from "@misty-ui/desktop";
import { afterEach, expect, it, vi } from "vitest";
import { cleanup, render, screen } from "@testing-library/react";
import { reviewInterval, useReviewRefresh } from "./reviewPreferences";
import { sourceControlValues } from "@/features/settings/sourceControl";
import { sourcePrompt } from "@misty/work/git/sourceDrafts";

afterEach(() => {
  cleanup();
  vi.useRealTimers();
  vi.unstubAllGlobals();
  vi.restoreAllMocks();
});

it("follows the host refresh cadence and leaves completed merges alone", () => {
  expect(reviewInterval("off")).toBeNull();
  expect(reviewInterval("default", { state: "open" })).toBe(60_000);
  expect(reviewInterval("reduced", { state: "OPEN" })).toBe(300_000);
  expect(reviewInterval("minimal", { state: "open" })).toBe(600_000);
  expect(reviewInterval("default", { state: "CLOSED" })).toBe(900_000);
  expect(reviewInterval("default", { state: "MERGED", checks: [] })).toBeNull();
  expect(
    reviewInterval("default", { state: "MERGED", checks: [{ name: "CI", status: "PENDING" }] }),
  ).toBe(60_000);
});

it("only refreshes visible idle panels without overlapping requests or firing after unmount", async () => {
  vi.useFakeTimers();
  let show!: (visible: boolean) => void;
  const visibility = vi.spyOn(document, "visibilityState", "get").mockReturnValue("visible");
  vi.stubGlobal(
    "IntersectionObserver",
    class {
      constructor(cb: (entries: { isIntersecting: boolean }[]) => void) {
        show = (visible) => cb([{ isIntersecting: visible }]);
      }
      observe() {}
      disconnect() {}
    },
  );
  let finish!: () => void;
  const reload = vi
    .fn()
    .mockReturnValueOnce(
      new Promise<void>((resolve) => {
        finish = resolve;
      }),
    )
    .mockResolvedValue(undefined);
  function Panel({ paused = false }: { paused?: boolean }) {
    const panel = useReviewRefresh(paused ? null : 60_000, reload);
    return (
      <section ref={panel}>
        <Textarea aria-label="Draft" />
      </section>
    );
  }
  const { rerender, unmount } = render(<Panel />);
  await vi.advanceTimersByTimeAsync(60_000);
  expect(reload).not.toHaveBeenCalled();
  show(true);
  const input = screen.getByLabelText("Draft");
  input.focus();
  await vi.advanceTimersByTimeAsync(60_000);
  expect(reload).not.toHaveBeenCalled();
  input.blur();
  await vi.advanceTimersByTimeAsync(60_000);
  expect(reload).toHaveBeenCalledTimes(1);
  show(false);
  show(true);
  await vi.advanceTimersByTimeAsync(120_000);
  expect(reload).toHaveBeenCalledTimes(1);
  finish();
  await vi.advanceTimersByTimeAsync(60_000);
  expect(reload).toHaveBeenCalledTimes(2);
  visibility.mockReturnValue("hidden");
  document.dispatchEvent(new Event("visibilitychange"));
  await vi.advanceTimersByTimeAsync(60_000);
  expect(reload).toHaveBeenCalledTimes(2);
  visibility.mockReturnValue("visible");
  document.dispatchEvent(new Event("visibilitychange"));
  rerender(<Panel paused />);
  await vi.advanceTimersByTimeAsync(60_000);
  expect(reload).toHaveBeenCalledTimes(2);
  unmount();
  show(true);
  await vi.advanceTimersByTimeAsync(60_000);
  expect(reload).toHaveBeenCalledTimes(2);
});

it("never places invalid heads, paths or disabled instructions into a prompt", () => {
  const settings = sourceControlValues({ templates: false, refresh: "unknown" });
  expect(settings.refresh).toBe("off");
  expect(() => sourcePrompt({ kind: "guide", number: 7, sha: "bad hash" }, settings, "")).toThrow();
  const text = sourcePrompt(
    { kind: "request", base: "/private/hidden" },
    settings,
    "private guide instructions",
  );
  expect(text).not.toMatch(/template|private|hidden/);
  expect(text).toContain("writing conventions");
});
