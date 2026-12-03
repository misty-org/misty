import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

const host = vi.hoisted(() => ({
  tauri: false,
  focus: undefined as undefined | ((event: { payload: boolean }) => void),
  unlisten: vi.fn(),
  failFocus: false,
  invoke: vi.fn(),
}));

vi.mock("./tauri", () => ({ hasTauriInternals: () => host.tauri }));
vi.mock("@tauri-apps/api/window", () => ({
  getCurrentWindow: () => ({
    onFocusChanged: (listener: (event: { payload: boolean }) => void) => {
      if (host.failFocus) return Promise.reject(new Error("no window"));
      host.focus = listener;
      return Promise.resolve(host.unlisten);
    },
  }),
}));
vi.mock("@tauri-apps/api/core", () => ({ invoke: host.invoke }));

const flush = () => new Promise((resolve) => setTimeout(resolve, 0));

beforeEach(() => {
  host.tauri = false;
  host.focus = undefined;
  host.failFocus = false;
  host.unlisten.mockReset();
  vi.resetModules();
});

describe("hearing when the window comes to the front", () => {
  it("uses the page's own focus outside the app and stops with the last listener", async () => {
    const { onWindowFocus } = await import("./window_focus");
    const one = vi.fn();
    const two = vi.fn();
    const stopOne = onWindowFocus(one);
    const stopTwo = onWindowFocus(two);
    window.dispatchEvent(new Event("focus"));
    expect(one).toHaveBeenCalledTimes(1);
    expect(two).toHaveBeenCalledTimes(1);
    stopOne();
    stopTwo();
    window.dispatchEvent(new Event("focus"));
    expect(one).toHaveBeenCalledTimes(1);
  });

  it("follows the native window in the app, only when it gains focus", async () => {
    host.tauri = true;
    const { onWindowFocus } = await import("./window_focus");
    const seen = vi.fn();
    const stop = onWindowFocus(seen);
    await flush();
    host.focus!({ payload: false });
    host.focus!({ payload: true });
    expect(seen).toHaveBeenCalledTimes(1);
    stop();
    await flush();
    expect(host.unlisten).toHaveBeenCalled();
  });

  it("falls back to the page's focus when the native window can't be heard", async () => {
    host.tauri = true;
    host.failFocus = true;
    const { onWindowFocus } = await import("./window_focus");
    const seen = vi.fn();
    const stop = onWindowFocus(seen);
    await flush();
    window.dispatchEvent(new Event("focus"));
    expect(seen).toHaveBeenCalledTimes(1);
    stop();
  });
});

describe("the debug events kept in development", () => {
  afterEach(() => localStorage.removeItem("misty.clientDebug.events.v1"));

  it("records events newest first and reads back only well-formed ones", async () => {
    const debug = await import("./client_debug");
    expect(debug.clientDebugEnabled()).toBe(true);
    const announced = vi.fn();
    window.addEventListener("misty-client-debug", announced);
    debug.recordClientDebugEvent({ level: "info", scope: "test", message: "first" });
    debug.recordClientDebugEvent({ level: "warn", scope: "test", message: "second" });
    window.removeEventListener("misty-client-debug", announced);
    expect(debug.readClientDebugEvents().map((event) => event.message)).toEqual([
      "second",
      "first",
    ]);
    expect(announced).toHaveBeenCalledTimes(2);
    localStorage.setItem(
      "misty.clientDebug.events.v1",
      JSON.stringify([
        { id: 1 },
        { id: "a", createdAt: "t", level: "info", scope: "s", message: "m" },
      ]),
    );
    expect(debug.readClientDebugEvents()).toHaveLength(1);
    localStorage.setItem("misty.clientDebug.events.v1", "{broken");
    expect(debug.readClientDebugEvents()).toEqual([]);
    localStorage.setItem("misty.clientDebug.events.v1", JSON.stringify({ not: "a list" }));
    expect(debug.readClientDebugEvents()).toEqual([]);
  });

  it("records page errors and unhandled rejections once installed", async () => {
    const debug = await import("./client_debug");
    debug.installClientDebugging();
    debug.installClientDebugging();
    const error = new Error("boom");
    window.dispatchEvent(new ErrorEvent("error", { message: "", error }));
    const rejection = (reason: unknown) => {
      const event = new Event("unhandledrejection") as Event & { reason: unknown };
      event.reason = reason;
      window.dispatchEvent(event);
    };
    rejection(new Error("lost"));
    rejection("plain");
    rejection({ code: 7 });
    const cyclic: Record<string, unknown> = {};
    cyclic.self = cyclic;
    rejection(cyclic);
    const events = debug.readClientDebugEvents();
    expect(events.map((event) => [event.scope, event.message])).toEqual([
      ["window.unhandledrejection", "Unhandled promise rejection"],
      ["window.unhandledrejection", "Unhandled promise rejection"],
      ["window.unhandledrejection", "plain"],
      ["window.unhandledrejection", "lost"],
      ["window.error", "Unhandled browser error"],
    ]);
    expect(events[1]!.detail).toBe('{"code":7}');
    expect(events[0]!.detail).toBeUndefined();
    expect(events[4]!.detail).toContain("boom");
  });
});

describe("files dragged out of Misty's own lists", () => {
  it("hands over the held files only for the current drag", async () => {
    const dragged = await import("./dragged_files");
    const token = dragged.holdDraggedFiles([{ name: "a", read: async () => new File([], "a") }]);
    expect(dragged.draggedFiles(token)).toHaveLength(1);
    const next = dragged.holdDraggedFiles([]);
    expect(dragged.draggedFiles(token)).toEqual([]);
    expect(await dragged.readDraggedFiles(next)).toEqual({ files: [], failed: [] });
  });
});

describe("what this computer runs", () => {
  afterEach(() => {
    delete (window as { __MISTY_PLATFORM__?: unknown }).__MISTY_PLATFORM__;
  });

  it("reads what the app published, else guesses from the browser", async () => {
    const os = await import("./os");
    expect(["macos", "windows", "linux"]).toContain(os.platform());
    expect(os.arch()).toBe("");
    expect(os.version()).toBe("");
    (window as { __MISTY_PLATFORM__?: unknown }).__MISTY_PLATFORM__ = {
      platform: "windows",
      arch: "x86_64",
      version: "11",
    };
    expect([os.platform(), os.arch(), os.version()]).toEqual(["windows", "x86_64", "11"]);
  });

  it("asks the app to start again", async () => {
    host.invoke.mockResolvedValueOnce(undefined);
    const { relaunch } = await import("./relaunch");
    await relaunch();
    expect(host.invoke).toHaveBeenCalledWith("app_relaunch");
  });
});
