import { cleanup, renderHook } from "@testing-library/react";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { useLiveCheckout } from "@/shared/lib/checkoutUpdates";

type Signal = "changed" | "timeout" | "cancelled";
const host = vi.hoisted(() => ({
  watch: vi.fn(),
  saved: new Set<(path: string) => void>(),
}));
vi.mock("./workspaceFilesHelpers", () => ({ watchWorkspace: host.watch }));
vi.mock("./workspaceDrafts", () => ({
  onAnyFileSaved: (listener: (path: string) => void) => {
    host.saved.add(listener);
    return () => void host.saved.delete(listener);
  },
}));
import { useWatchedCheckout } from "./watchCheckout";

let answers: ((signal: Signal) => void)[] = [];
const answer = async (signal: Signal) => {
  answers.shift()!(signal);
  await vi.advanceTimersByTimeAsync(0);
};

beforeEach(() => {
  vi.useFakeTimers();
  answers = [];
  host.watch.mockReset().mockImplementation((_account, _root, _id, stop?: boolean) =>
    stop
      ? Promise.resolve("cancelled")
      : new Promise<Signal>((resolve) => {
          answers.push(resolve);
        }),
  );
});
afterEach(() => {
  cleanup();
  vi.useRealTimers();
});

const show = (folder: string, root = folder) => {
  const reload = vi.fn();
  const view = renderHook(() => {
    useWatchedCheckout("ana", folder, root);
    useLiveCheckout(folder, reload);
  });
  return { reload, ...view };
};

it("keeps asking and gathers a busy folder into one update at a time", async () => {
  const { reload, unmount } = show("/work/app");
  await answer("timeout");
  expect(reload).not.toHaveBeenCalled();
  await answer("changed");
  expect(reload).toHaveBeenCalledTimes(1);
  await answer("changed");
  await answer("changed");
  expect(reload).toHaveBeenCalledTimes(1);
  await vi.advanceTimersByTimeAsync(1500);
  expect(reload).toHaveBeenCalledTimes(2);
  const id = host.watch.mock.calls[0]![2];
  expect(new Set(host.watch.mock.calls.map((call) => call[2]))).toEqual(new Set([id]));
  unmount();
  expect(host.watch).toHaveBeenLastCalledWith("ana", "/work/app", id, true);
});

it("shares one watch between views of the same folder", async () => {
  const work = show("/link/app", "/work/app");
  const editor = show("/work/app");
  expect(host.watch).toHaveBeenCalledTimes(1);
  await answer("changed");
  expect(work.reload).toHaveBeenCalledTimes(1);
  expect(editor.reload).toHaveBeenCalledTimes(1);
  work.unmount();
  expect(host.watch.mock.calls.some((call) => call[3])).toBe(false);
  editor.unmount();
  expect(host.watch.mock.calls.some((call) => call[3])).toBe(true);
});

it("waits for the page to show before it reads again", async () => {
  const visible = vi.spyOn(document, "visibilityState", "get").mockReturnValue("hidden");
  const { reload } = show("/work/app");
  await answer("changed");
  await vi.advanceTimersByTimeAsync(5000);
  expect(reload).not.toHaveBeenCalled();
  visible.mockReturnValue("visible");
  document.dispatchEvent(new Event("visibilitychange"));
  await vi.advanceTimersByTimeAsync(0);
  expect(reload).toHaveBeenCalledTimes(1);
  visible.mockRestore();
});

it("looks at another computer's folder after a save and on return", async () => {
  const { reload, unmount } = show("ssh:box:/srv/app");
  expect(host.watch).not.toHaveBeenCalled();
  for (const listener of host.saved) listener("ssh:box:/srv/app/a.ts");
  await vi.advanceTimersByTimeAsync(0);
  expect(reload).toHaveBeenCalledTimes(1);
  window.dispatchEvent(new Event("focus"));
  await vi.advanceTimersByTimeAsync(1500);
  expect(reload).toHaveBeenCalledTimes(2);
  unmount();
  expect(host.saved.size).toBe(0);
});
