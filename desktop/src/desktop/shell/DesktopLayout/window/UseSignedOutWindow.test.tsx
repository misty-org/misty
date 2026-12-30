import { act, cleanup, renderHook } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

type FakeWindow = ReturnType<typeof fakeWindow>;

function fakeWindow(
  label: string,
  state: Partial<Record<string, boolean>> = {},
  size = { width: 1400, height: 900 },
) {
  const calls: unknown[][] = [];
  const record =
    (name: string, result?: unknown) =>
    async (...args: unknown[]) => {
      calls.push([name, ...args]);
      return result;
    };
  return {
    label,
    calls,
    isFullscreen: record("isFullscreen", state.fullscreen ?? false),
    setFullscreen: record("setFullscreen"),
    isMaximized: record("isMaximized", state.maximized ?? false),
    unmaximize: record("unmaximize"),
    maximize: record("maximize"),
    innerSize: record("innerSize", size),
    scaleFactor: record("scaleFactor", 2),
    outerPosition: record("outerPosition", { x: 30, y: 40 }),
    setSize: record("setSize"),
    setPosition: record("setPosition"),
    center: record("center"),
    setResizable: record("setResizable"),
    setMaximizable: record("setMaximizable"),
    isVisible: record("isVisible", state.visible ?? true),
    hide: record("hide"),
    show: record("show"),
    setFocus: record("setFocus"),
  };
}

const native = vi.hoisted(() => ({
  tauri: true,
  current: undefined as unknown,
  all: [] as unknown[],
}));

vi.mock("@/shared/platform/tauri", () => ({ hasTauriInternals: () => native.tauri }));
vi.mock("@tauri-apps/api/window", () => ({
  getCurrentWindow: () => native.current,
  getAllWindows: async () => native.all,
}));
vi.mock("@tauri-apps/api/dpi", () => ({
  LogicalSize: class {
    constructor(
      public width: number,
      public height: number,
    ) {}
  },
}));

const { isSignedOutWindowLocked, useOtherWindowsHiddenWhileAddingAccount, useSignedOutWindow } =
  await import("./use_signed_out_window");

const names = (window: FakeWindow) => window.calls.map(([name]) => name);
const sizes = (window: FakeWindow) =>
  window.calls.filter(([name]) => name === "setSize").map(([, size]) => size);
const settle = () =>
  act(async () => {
    for (let i = 0; i < 20; i++) await Promise.resolve();
  });
const frame = () =>
  act(async () => {
    await new Promise((resolve) => requestAnimationFrame(() => resolve(undefined)));
    for (let i = 0; i < 5; i++) await Promise.resolve();
  });

beforeEach(() => {
  native.tauri = true;
  native.current = fakeWindow("window-main");
  native.all = [];
  document.body.innerHTML = "";
});
afterEach(cleanup);

describe("the signed-out window", () => {
  it("shrinks a full-screen, maximized window to the sign-in size and puts it back after", async () => {
    const window = fakeWindow("window-main", { fullscreen: true, maximized: true });
    native.current = window;
    const { rerender } = renderHook(({ out }) => useSignedOutWindow(out), {
      initialProps: { out: true },
    });
    expect(isSignedOutWindowLocked()).toBe(true);
    await settle();
    expect(names(window)).toEqual(
      expect.arrayContaining(["setFullscreen", "unmaximize", "center", "setResizable"]),
    );
    expect(sizes(window)[0]).toEqual({ width: 760, height: 640 });
    window.calls.length = 0;
    rerender({ out: false });
    expect(isSignedOutWindowLocked()).toBe(false);
    await settle();
    expect(window.calls).toEqual(
      expect.arrayContaining([
        ["setResizable", true],
        ["setMaximizable", true],
        ["setSize", { width: 1400, height: 900 }],
        ["setPosition", { x: 30, y: 40 }],
        ["maximize"],
      ]),
    );
  });

  it("opens like a new window when it was already the sign-in size", async () => {
    const window = fakeWindow("window-main", {}, { width: 1520, height: 1280 });
    native.current = window;
    Object.defineProperty(globalThis.screen, "availWidth", { configurable: true, value: 1512 });
    Object.defineProperty(globalThis.screen, "availHeight", { configurable: true, value: 760 });
    const { rerender } = renderHook(({ out }) => useSignedOutWindow(out), {
      initialProps: { out: true },
    });
    await settle();
    window.calls.length = 0;
    rerender({ out: false });
    await settle();
    expect(sizes(window)).toEqual([{ width: 1280, height: 760 }]);
    expect(names(window)).toContain("center");
    expect(names(window)).not.toContain("setPosition");
  });

  it("grows to fit a taller sign-in page", async () => {
    const window = fakeWindow("window-main");
    native.current = window;
    Object.defineProperty(globalThis.screen, "availHeight", { configurable: true, value: 2000 });
    const { unmount } = renderHook(() => useSignedOutWindow(true));
    await settle();
    const page = document.createElement("div");
    page.dataset.slot = "step-page";
    const content = document.createElement("div");
    content.dataset.slot = "step-page-content";
    Object.defineProperty(content, "offsetHeight", { configurable: true, value: 1200 });
    page.append(content);
    act(() => document.body.append(page));
    await settle();
    await frame();
    const last = sizes(window).at(-1) as { width: number; height: number };
    expect(last.width).toBe(760);
    expect(last.height).toBeGreaterThanOrEqual(1200);
    unmount();
  });

  it("leaves the window alone while signed in or in a browser", async () => {
    const window = fakeWindow("window-main");
    native.current = window;
    renderHook(() => useSignedOutWindow(false));
    native.tauri = false;
    renderHook(() => useSignedOutWindow(true));
    await settle();
    expect(window.calls).toEqual([]);
  });
});

describe("adding an account", () => {
  it("hides the other visible app windows and brings them back after", async () => {
    const current = fakeWindow("window-main");
    const other = fakeWindow("window-2");
    const hiddenAlready = fakeWindow("window-3", { visible: false });
    const overlay = fakeWindow("overlay");
    native.current = current;
    native.all = [current, other, hiddenAlready, overlay];
    const { rerender } = renderHook(
      ({ adding }) => useOtherWindowsHiddenWhileAddingAccount(adding),
      {
        initialProps: { adding: true },
      },
    );
    await settle();
    expect(names(other)).toContain("hide");
    expect(names(hiddenAlready)).not.toContain("hide");
    expect(names(overlay)).toEqual([]);
    expect(names(current)).not.toContain("hide");
    rerender({ adding: false });
    await settle();
    expect(names(other)).toContain("show");
    expect(names(hiddenAlready)).not.toContain("show");
    expect(names(current)).toContain("setFocus");
  });

  it("does nothing in a browser", async () => {
    native.tauri = false;
    const other = fakeWindow("window-2");
    native.all = [other];
    renderHook(() => useOtherWindowsHiddenWhileAddingAccount(true));
    await settle();
    expect(other.calls).toEqual([]);
  });
});
