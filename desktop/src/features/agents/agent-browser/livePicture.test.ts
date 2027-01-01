import { afterEach, beforeEach, expect, it, vi } from "vitest";

const host = vi.hoisted(() => ({
  calls: [] as Array<{ command: string; args: any }>,
  refuse: false,
}));
vi.mock("@tauri-apps/api/core", () => ({
  Channel: class {
    onmessage: (message: any) => void = () => undefined;
  },
  invoke: vi.fn(async (command: string, args: any) => {
    host.calls.push({ command, args });
    if (host.refuse && command === "browser_live_picture_start") throw new Error("no page");
  }),
}));

import { watchLivePicture, type LivePictureState } from "./livePicture";

const named = (command: string) =>
  host.calls.filter((call) => call.command === `browser_live_picture_${command}`);
const drawn = vi.fn();
const closed = vi.fn();
const states: LivePictureState[] = [];
let stop: () => void;

function watch() {
  const canvas = document.createElement("canvas");
  Object.defineProperties(canvas, {
    clientWidth: { value: 320 },
    clientHeight: { value: 180 },
    getContext: { value: () => ({ drawImage: drawn, clearRect: vi.fn() }) },
  });
  stop = watchLivePicture({
    canvas,
    viewId: "agent-1",
    runId: "run-1",
    onState: (state) => states.push(state),
  });
  return canvas;
}

beforeEach(() => {
  host.calls.length = 0;
  host.refuse = false;
  states.length = 0;
  drawn.mockReset();
  closed.mockReset();
  vi.stubGlobal(
    "createImageBitmap",
    vi.fn(async () => ({ width: 640, height: 360, close: closed })),
  );
  vi.stubGlobal(
    "ResizeObserver",
    class {
      observe() {}
      disconnect() {}
    },
  );
});
afterEach(() => {
  stop();
  vi.unstubAllGlobals();
  vi.useRealTimers();
});

it("asks for the next picture only once it drew this one", async () => {
  const canvas = watch();
  const [start] = named("start");
  expect(start!.args.request).toMatchObject({
    id: "agent-1",
    runId: "run-1",
    width: 320 * window.devicePixelRatio,
  });
  expect(named("seen")).toHaveLength(0);
  start!.args.frames.onmessage(new ArrayBuffer(8));
  await vi.waitFor(() => expect(named("seen")).toHaveLength(1));
  expect(named("seen")[0]!.args.streamId).toBe(start!.args.request.streamId);
  expect(drawn).toHaveBeenCalledOnce();
  expect(closed).toHaveBeenCalledOnce();
  expect(canvas.width).toBe(640);
  expect(states).toEqual(["live"]);
});

it("says when the page is private, and stops with its view", async () => {
  watch();
  const [start] = named("start");
  start!.args.notes.onmessage("private");
  await vi.waitFor(() => expect(states).toEqual(["private"]));
  stop();
  await vi.waitFor(() => expect(named("stop")).toHaveLength(1));
  start!.args.frames.onmessage(new ArrayBuffer(8));
  await Promise.resolve();
  expect(drawn).not.toHaveBeenCalled();
});

it("starts again when the stream ends while it is still wanted, and gives up in the end", async () => {
  vi.useFakeTimers();
  watch();
  named("start")[0]!.args.notes.onmessage("ended");
  expect(states).toEqual(["waiting"]);
  host.refuse = true;
  await vi.advanceTimersByTimeAsync(1_000);
  expect(named("start")).toHaveLength(2);
  await vi.advanceTimersByTimeAsync(60_000);
  expect(named("start")).toHaveLength(9);
});
