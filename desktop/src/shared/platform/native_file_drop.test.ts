import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

type DropPayload =
  | { type: "enter" | "over"; position: { x: number; y: number }; paths?: string[] }
  | { type: "drop"; position: { x: number; y: number }; paths: string[] }
  | { type: "leave" };

const native = vi.hoisted(() => ({
  handler: undefined as undefined | ((event: { payload: DropPayload }) => Promise<void> | void),
  invoke: vi.fn(),
  tauri: true,
  os: "macos" as "macos" | "windows" | "linux",
  failListen: false,
}));

vi.mock("@tauri-apps/api/webview", () => ({
  getCurrentWebview: () => ({
    onDragDropEvent: (handler: typeof native.handler) => {
      if (native.failListen) return Promise.reject(new Error("no webview"));
      native.handler = handler;
      return Promise.resolve(() => undefined);
    },
  }),
}));
vi.mock("@tauri-apps/api/window", () => ({
  getCurrentWindow: () => ({
    innerSize: async () => ({ width: 2000, height: 1200 }),
    scaleFactor: async () => 2,
  }),
}));
vi.mock("@tauri-apps/api/core", () => ({ invoke: native.invoke }));
vi.mock("./tauri", () => ({ hasTauriInternals: () => native.tauri }));
vi.mock("./desktop_os", () => ({ desktopOs: () => native.os }));

async function load() {
  vi.resetModules();
  return await import("./native_file_drop");
}

function zone(element: HTMLElement, enabled = true) {
  return {
    element,
    enabled: () => enabled,
    hover: vi.fn(),
    drop: vi.fn(),
    error: vi.fn(),
  };
}

const flush = () => new Promise((resolve) => setTimeout(resolve, 0));

describe("files dropped onto the window from the system", () => {
  let outer: HTMLElement;
  let inner: HTMLElement;
  let hit: Element | null;

  beforeEach(() => {
    native.handler = undefined;
    native.invoke.mockReset();
    native.tauri = true;
    native.os = "macos";
    native.failListen = false;
    outer = document.createElement("div");
    inner = document.createElement("div");
    outer.append(inner);
    document.body.append(outer);
    hit = inner;
    Object.defineProperty(window, "innerWidth", { configurable: true, value: 1000 });
    Object.defineProperty(window, "innerHeight", { configurable: true, value: 600 });
    document.elementFromPoint = vi.fn(() => hit);
  });

  afterEach(() => {
    outer.remove();
  });

  it("lights the innermost zone under the pointer and hands it the dropped files", async () => {
    const { registerFileDropZone } = await load();
    const big = zone(outer);
    const small = zone(inner);
    const stopBig = registerFileDropZone(big);
    const stopSmall = registerFileDropZone(small);
    await flush();
    await native.handler!({ payload: { type: "over", position: { x: 100, y: 50 } } });
    expect(document.elementFromPoint).toHaveBeenCalledWith(100, 50);
    expect(small.hover).toHaveBeenCalledWith(true);
    expect(big.hover).not.toHaveBeenCalled();

    native.invoke.mockResolvedValueOnce(new TextEncoder().encode("hello").buffer);
    native.invoke.mockResolvedValueOnce(new Uint8Array([1, 2]).buffer);
    await native.handler!({
      payload: {
        type: "drop",
        position: { x: 100, y: 50 },
        paths: ["/a/notes.md", "C:\\b\\Photo.JPG"],
      },
    });
    expect(small.hover).toHaveBeenLastCalledWith(false);
    const files = small.drop.mock.calls[0]![0] as File[];
    expect(files.map((file) => [file.name, file.type])).toEqual([
      ["notes.md", "text/markdown"],
      ["Photo.JPG", "image/jpeg"],
    ]);
    expect(native.invoke).toHaveBeenCalledWith("dropped_file_read", { path: "/a/notes.md" });
    stopSmall();
    stopBig();
  });

  it("passes over a zone that is turned off or no longer on the page", async () => {
    const { registerFileDropZone } = await load();
    const off = zone(inner, false);
    registerFileDropZone(off);
    const gone = zone(document.createElement("div"));
    registerFileDropZone(gone);
    await flush();
    await native.handler!({
      payload: { type: "drop", position: { x: 1, y: 1 }, paths: ["/x.txt"] },
    });
    expect(off.drop).not.toHaveBeenCalled();
    expect(gone.drop).not.toHaveBeenCalled();
    expect(native.invoke).not.toHaveBeenCalled();
  });

  it("clears the light when the drag leaves the window or its zone goes away", async () => {
    const { registerFileDropZone } = await load();
    const one = zone(inner);
    const stop = registerFileDropZone(one);
    await flush();
    await native.handler!({ payload: { type: "enter", position: { x: 5, y: 5 } } });
    expect(one.hover).toHaveBeenLastCalledWith(true);
    await native.handler!({ payload: { type: "leave" } });
    expect(one.hover).toHaveBeenLastCalledWith(false);
    await native.handler!({ payload: { type: "over", position: { x: 5, y: 5 } } });
    stop();
    expect(one.hover).toHaveBeenLastCalledWith(false);
    hit = null;
    await native.handler!({ payload: { type: "over", position: { x: 5, y: 5 } } });
  });

  it("says which file couldn't be read and still drops the rest", async () => {
    const { registerFileDropZone } = await load();
    const one = zone(inner);
    registerFileDropZone(one);
    await flush();
    native.invoke.mockRejectedValueOnce("Misty can't open locked.pdf.");
    native.invoke.mockRejectedValueOnce(new Error("disk"));
    native.invoke.mockResolvedValueOnce(new ArrayBuffer(3));
    await native.handler!({
      payload: {
        type: "drop",
        position: { x: 1, y: 1 },
        paths: ["/locked.pdf", "/odd.xyz", "/ok.wav"],
      },
    });
    expect(one.error).toHaveBeenCalledWith("Misty can't open locked.pdf.");
    const files = one.drop.mock.calls[0]![0] as File[];
    expect(files.map((file) => [file.name, file.type])).toEqual([["ok.wav", "audio/wav"]]);
  });

  it("waits for a file the system hasn't finished handing over", async () => {
    vi.useFakeTimers();
    try {
      const { readDropped } = await load();
      native.invoke
        .mockRejectedValueOnce("That file wasn't dropped yet")
        .mockRejectedValueOnce("That file wasn't dropped yet")
        .mockResolvedValueOnce(new ArrayBuffer(1));
      const reading = readDropped(["/late.csv"]);
      await vi.runAllTimersAsync();
      const { files, failed } = await reading;
      expect(failed).toEqual([]);
      expect(files[0]!.type).toBe("text/csv");
      expect(native.invoke).toHaveBeenCalledTimes(3);

      native.invoke.mockReset();
      native.invoke.mockRejectedValue("Still wasn't dropped");
      const giving = readDropped(["/never"]);
      await vi.runAllTimersAsync();
      expect((await giving).failed).toEqual(["Still wasn't dropped"]);
      expect(native.invoke).toHaveBeenCalledTimes(5);
    } finally {
      vi.useRealTimers();
    }
  });

  it("reads the drop's position in pixels on Windows", async () => {
    native.os = "windows";
    const { registerFileDropZone } = await load();
    registerFileDropZone(zone(inner));
    await flush();
    await native.handler!({ payload: { type: "over", position: { x: 200, y: 120 } } });
    expect(document.elementFromPoint).toHaveBeenCalledWith(100, 60);
  });

  it("listens for nothing outside the app and tries again after a failed start", async () => {
    native.tauri = false;
    let mod = await load();
    mod.registerFileDropZone(zone(inner));
    await flush();
    expect(native.handler).toBeUndefined();

    native.tauri = true;
    native.failListen = true;
    mod = await load();
    mod.registerFileDropZone(zone(inner));
    await flush();
    expect(native.handler).toBeUndefined();
    native.failListen = false;
    mod.registerFileDropZone(zone(inner));
    await flush();
    expect(native.handler).toBeDefined();
  });
});
