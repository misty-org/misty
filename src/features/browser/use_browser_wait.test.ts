import { act, cleanup, renderHook } from "@testing-library/react";
import { afterEach, expect, it, vi } from "vitest";
import { useBrowserWait } from "./use_browser_wait";

afterEach(() => {
  cleanup();
  vi.useRealTimers();
});

it("displays only the host after five seconds and cancels on owner, page or completion", () => {
  vi.useFakeTimers();
  const start = {
    owner: "account/space/window",
    page: "preview-a",
    url: "http://localhost:4321/private?q=secret#secret",
    loading: true,
  };
  const { result, rerender, unmount } = renderHook(
    (value) => useBrowserWait(value.owner, value.page, value.url, value.loading),
    { initialProps: start },
  );
  act(() => vi.advanceTimersByTime(4999));
  expect(result.current).toBeUndefined();
  act(() => vi.advanceTimersByTime(1));
  expect(result.current).toBe("localhost:4321");
  rerender({ ...start, owner: "other" });
  expect(result.current).toBeUndefined();
  act(() => vi.advanceTimersByTime(4900));
  rerender({ ...start, owner: "other", page: "preview-b" });
  act(() => vi.advanceTimersByTime(101));
  expect(result.current).toBeUndefined();
  act(() => vi.advanceTimersByTime(4900));
  expect(result.current).toBe("localhost:4321");
  rerender({ ...start, loading: false });
  expect(result.current).toBeUndefined();
  rerender(start);
  expect(result.current).toBeUndefined();
  unmount();
  expect(vi.getTimerCount()).toBe(0);
});

it.each(["about:blank", "file:///secret", "http://user:password@test.invalid/", "not a url"])(
  "does not retain a location outside ordinary web pages (%s)",
  (url) => {
    vi.useFakeTimers();
    const { result } = renderHook(() => useBrowserWait("owner", "tab", url, true));
    act(() => vi.advanceTimersByTime(10000));
    expect(result.current).toBeUndefined();
  },
);

it("resets the delay for a new navigation in the same preview", () => {
  vi.useFakeTimers();
  const { result, rerender } = renderHook(
    (load: symbol) => useBrowserWait("owner", "preview", "http://localhost:4321", load),
    { initialProps: Symbol() },
  );
  act(() => vi.advanceTimersByTime(4800));
  rerender(Symbol());
  act(() => vi.advanceTimersByTime(200));
  expect(result.current).toBeUndefined();
  act(() => vi.advanceTimersByTime(4800));
  expect(result.current).toBe("localhost:4321");
});
