import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

const host = vi.hoisted(() => ({
  tauriInvoke: vi.fn(),
  nativeInvoke: vi.fn(),
  listeners: [] as ((event: { payload: unknown }) => void)[],
  stop: vi.fn(),
}));

vi.mock("@tauri-apps/api/core", () => ({ invoke: host.tauriInvoke }));
vi.mock("@tauri-apps/api/event", () => ({
  listen: vi.fn(async (_name: string, listener: (event: { payload: unknown }) => void) => {
    host.listeners.push(listener);
    return host.stop;
  }),
}));
vi.mock("@/native", () => ({ invoke: host.nativeInvoke }));

import { createAppPageLink, SDK_LANE, type AppPageLink } from "./native_app_link";

const MOUNT = "mount-1";

const pageEvent = (kind: string, body?: string, mount = MOUNT) => {
  for (const listener of [...host.listeners]) listener({ payload: { mount, kind, body } });
};

const tick = () => new Promise((resolve) => setImmediate(resolve));

type Posted = { mount: string; body: string; doc?: string };

const posts = () =>
  host.nativeInvoke.mock.calls
    .filter(([command]) => command === "space_app_page_post")
    .map(([, args]) => {
      const sent = args as Posted;
      return { doc: sent.doc, body: JSON.parse(sent.body) as Record<string, unknown> };
    });

const sentFrames = () =>
  posts().flatMap(({ body }) => (body.frames as [string, unknown][] | undefined) ?? []);

let links: AppPageLink[] = [];

function open() {
  const link = createAppPageLink(MOUNT);
  links.push(link);
  return link;
}

function lane(link: AppPageLink, name = SDK_LANE, extra: Record<string, unknown> = {}) {
  const channel = new MessageChannel();
  const received: unknown[] = [];
  channel.port1.onmessage = (event) => received.push(event.data);
  link.frame.postMessage({ type: name, ...extra }, "*", [channel.port2]);
  return { port: channel.port1, received };
}

beforeEach(() => {
  host.listeners.length = 0;
  host.tauriInvoke.mockReset();
  host.nativeInvoke.mockReset();
  host.nativeInvoke.mockResolvedValue(undefined);
  host.stop.mockReset();
});

afterEach(() => {
  for (const link of links) link.dispose();
  links = [];
  vi.useRealTimers();
});

describe("starting an app page's lanes", () => {
  it("tells the page which lane opened and what came with it", async () => {
    const link = open();
    lane(link, SDK_LANE, { version: 2 });
    await vi.waitFor(() => expect(posts()).toHaveLength(1));
    expect(posts()[0]!.body).toEqual({ start: { lane: SDK_LANE, message: { version: 2 } } });
    expect(host.nativeInvoke.mock.calls[0]![1]).toMatchObject({ mount: MOUNT });
  });

  it("ignores a start that carries no port", async () => {
    const link = open();
    link.frame.postMessage({ type: SDK_LANE }, "*", []);
    link.frame.postMessage("not a message", "*", [new MessageChannel().port2]);
    await new Promise((resolve) => setTimeout(resolve, 40));
    expect(posts()).toEqual([]);
  });

  it("names the page's document once the page is ready", async () => {
    const link = open();
    const ready = vi.fn();
    link.onReady(ready);
    pageEvent("ready", "doc-7");
    expect(ready).toHaveBeenCalledOnce();
    lane(link);
    await vi.waitFor(() => expect(posts()).toHaveLength(1));
    expect(posts()[0]!.doc).toBe("doc-7");
  });
});

describe("frames from Misty to the app", () => {
  it("sends small bytes inline and large bytes as an upload", async () => {
    host.tauriInvoke.mockResolvedValue(undefined);
    const link = open();
    const { port } = lane(link);
    const big = new Uint8Array(20_000).fill(7);
    port.postMessage({ t: "res", id: 1, ok: true, result: { small: new Uint8Array([1, 2]), big } });
    await vi.waitFor(() => expect(sentFrames()).toHaveLength(1));
    const [, frame] = sentFrames()[0] as [string, { result: Record<string, unknown> }];
    expect(frame.result.small).toEqual({ $mistyBytes: "AQI=", k: "Uint8Array" });
    const upload = frame.result.big as { r: string; k: string };
    expect(upload.k).toBe("Uint8Array");
    const put = host.tauriInvoke.mock.calls.find(
      ([command]) => command === "space_app_page_put_bytes",
    );
    expect(put![2]).toEqual({ headers: { "x-misty-mount": MOUNT, "x-misty-ref": upload.r } });
    expect((put![1] as Uint8Array).byteLength).toBe(20_000);
  });

  it("answers the app's request with an error when its answer can't be sent", async () => {
    const link = open();
    const { port } = lane(link);
    port.postMessage({ t: "res", id: 4, ok: true, result: 10n });
    await vi.waitFor(() => expect(sentFrames()).toHaveLength(1));
    expect(sentFrames()[0]).toEqual([
      SDK_LANE,
      {
        t: "res",
        id: 4,
        ok: false,
        error: { code: "internal", message: expect.stringContaining("bigint") },
      },
    ]);
  });

  it("ends a subscription whose event can't be sent and tells Misty's side to stop", async () => {
    const link = open();
    const { port, received } = lane(link);
    port.postMessage({ t: "evt", id: 9, data: 5n });
    await vi.waitFor(() => expect(sentFrames()).toHaveLength(1));
    expect(sentFrames()[0]).toEqual([
      SDK_LANE,
      { t: "end", id: 9, error: { code: "internal", message: expect.any(String) } },
    ]);
    await vi.waitFor(() => expect(received).toEqual([{ t: "unsub", id: 9 }]));
  });

  it("refuses a screen command that can't be sent", async () => {
    const link = open();
    const { port, received } = lane(link, "misty:screen");
    port.postMessage({ t: "cmd", id: 3, name: "read", args: { at: 1n } });
    await vi.waitFor(() => expect(received).toHaveLength(1));
    expect(received[0]).toMatchObject({ t: "cmd-res", id: 3, ok: false });
  });

  it("splits a large batch into several posts", async () => {
    const link = open();
    const { port } = lane(link, "misty:screen");
    const long = "x".repeat(150_000);
    port.postMessage({ t: "cmd", id: 1, text: long });
    port.postMessage({ t: "cmd", id: 2, text: long });
    await vi.waitFor(() => expect(sentFrames()).toHaveLength(2));
    expect(posts().filter(({ body }) => body.frames)).toHaveLength(2);
  });

  it("drops what was queued before the page reloaded", async () => {
    const link = open();
    const { port } = lane(link, "misty:screen");
    await vi.waitFor(() => expect(posts()).toHaveLength(1));
    port.postMessage({ t: "cmd", id: 1 });
    await tick();
    pageEvent("opened");
    await new Promise((resolve) => setTimeout(resolve, 40));
    expect(sentFrames()).toEqual([]);
  });

  it("tries a failed answer again later", async () => {
    vi.useFakeTimers({ toFake: ["setTimeout", "clearTimeout", "requestAnimationFrame"] });
    host.nativeInvoke.mockImplementation(async (_command: string, args: Posted) => {
      if (JSON.parse(args.body).frames) throw new Error("page gone");
    });
    const warn = vi.spyOn(console, "warn").mockImplementation(() => {});
    const link = open();
    const { port } = lane(link);
    await vi.advanceTimersByTimeAsync(20);
    port.postMessage({ t: "res", id: 1, ok: true, result: 1 });
    for (let round = 0; round < 6; round++) {
      await tick();
      await vi.advanceTimersByTimeAsync(20_000);
    }
    const answers = sentFrames().filter(([, frame]) => (frame as { ok?: boolean }).ok === false);
    expect(answers.length).toBe(3);
    expect(warn).toHaveBeenCalledWith(
      "Misty couldn't tell the app that its message didn't arrive.",
    );
  });
});

describe("frames from the app to Misty", () => {
  it("hands the app's frames to their lane with their bytes rebuilt", async () => {
    host.tauriInvoke.mockImplementation(async (command: string) =>
      command === "space_app_page_take_bytes" ? new Uint8Array([9, 8]).buffer : undefined,
    );
    const link = open();
    const { received } = lane(link);
    pageEvent(
      "frames",
      JSON.stringify([
        [
          SDK_LANE,
          {
            t: "req",
            id: 1,
            params: {
              inline: { $mistyBytes: "AQI=", k: "Uint8Array" },
              loaded: { $mistyBytes: "", r: "ref-1", k: "ArrayBuffer" },
              view: { $mistyBytes: "AQIDBA==", k: "Uint16Array" },
              data: { $mistyBytes: "AQ==", k: "DataView" },
              list: [1, "two"],
            },
          },
        ],
      ]),
    );
    await vi.waitFor(() => expect(received).toHaveLength(1));
    const params = (received[0] as { params: Record<string, unknown> }).params;
    expect(Array.from(params.inline as Uint8Array)).toEqual([1, 2]);
    expect(Array.from(new Uint8Array(params.loaded as ArrayBuffer))).toEqual([9, 8]);
    expect(Object.prototype.toString.call(params.view)).toBe("[object Uint16Array]");
    expect((params.view as Uint16Array).length).toBe(2);
    expect(Object.prototype.toString.call(params.data)).toBe("[object DataView]");
    expect(params.list).toEqual([1, "two"]);
    expect(host.tauriInvoke).toHaveBeenCalledWith("space_app_page_take_bytes", {
      mount: MOUNT,
      reference: "ref-1",
    });
  });

  it("lets go of uploaded bytes sent to a lane that isn't open", async () => {
    host.tauriInvoke.mockResolvedValue(undefined);
    open();
    pageEvent(
      "frames",
      JSON.stringify([["misty:other", { t: "evt", data: { $mistyBytes: "", r: "ref-2" } }]]),
    );
    await vi.waitFor(() =>
      expect(host.tauriInvoke).toHaveBeenCalledWith("space_app_page_take_bytes", {
        mount: MOUNT,
        reference: "ref-2",
        discard: true,
      }),
    );
  });

  it("answers a request whose bytes Misty can't read", async () => {
    const link = open();
    lane(link);
    pageEvent(
      "frames",
      JSON.stringify([[SDK_LANE, { t: "req", id: 5, data: { $mistyBytes: "AQ==", k: "Weird" } }]]),
    );
    await vi.waitFor(() =>
      expect(sentFrames()).toContainEqual([
        SDK_LANE,
        { t: "res", id: 5, ok: false, error: { code: "internal", message: expect.any(String) } },
      ]),
    );
  });

  it("ends a subscription whose request Misty can't read", async () => {
    const link = open();
    lane(link);
    pageEvent(
      "frames",
      JSON.stringify([[SDK_LANE, { t: "sub", id: 6, data: { $mistyBytes: "", k: "Nope" } }]]),
    );
    await vi.waitFor(() =>
      expect(sentFrames()).toContainEqual([
        SDK_LANE,
        { t: "end", id: 6, error: { code: "internal", message: expect.any(String) } },
      ]),
    );
  });

  it("fails a screen command's answer that can't be read", async () => {
    const link = open();
    const { received } = lane(link, "misty:screen");
    pageEvent(
      "frames",
      JSON.stringify([
        ["misty:screen", { t: "cmd-res", id: 2, result: { $mistyBytes: "", k: "?" } }],
      ]),
    );
    await vi.waitFor(() =>
      expect(received).toEqual([{ t: "cmd-res", id: 2, ok: false, error: expect.any(String) }]),
    );
  });

  it("skips frames that aren't JSON or aren't lane pairs", async () => {
    const link = open();
    const { received } = lane(link);
    pageEvent("frames", "not json");
    pageEvent("frames", JSON.stringify({ lane: 1 }));
    pageEvent("frames", JSON.stringify([[1, {}], "loose", [SDK_LANE, { t: "evt", id: 1 }]]));
    await vi.waitFor(() => expect(received).toEqual([{ t: "evt", id: 1 }]));
  });
});

describe("page events", () => {
  it("passes on the page's own events and ignores other mounts", () => {
    const link = open();
    const seen = vi.fn();
    const left = vi.fn();
    link.onPageEvent(seen);
    link.onLeft(left);
    pageEvent("title", JSON.stringify({ title: "Board" }));
    pageEvent("title", JSON.stringify({ title: "Other" }), "mount-2");
    pageEvent("empty");
    pageEvent("broken", "{");
    pageEvent("opened");
    expect(seen.mock.calls).toEqual([
      ["title", { title: "Board" }],
      ["empty", null],
    ]);
    expect(left).toHaveBeenCalledOnce();
  });

  it("warns when a message from the app went missing", () => {
    const warn = vi.spyOn(console, "warn").mockImplementation(() => {});
    open();
    pageEvent("lost");
    expect(warn).toHaveBeenCalledWith("A message from the app didn't reach Misty.");
  });

  it("stops listening once disposed", async () => {
    const link = open();
    const ready = vi.fn();
    link.onReady(ready);
    link.dispose();
    link.dispose();
    pageEvent("ready");
    expect(ready).not.toHaveBeenCalled();
    await vi.waitFor(() => expect(host.stop).toHaveBeenCalledOnce());
  });

  it("takes uploaded bytes on request", async () => {
    host.tauriInvoke.mockResolvedValue(new Uint8Array([4]).buffer);
    const link = open();
    expect(Array.from(await link.takeBytes("ref-9"))).toEqual([4]);
  });

  it("closes the old port when a lane starts again", async () => {
    const link = open();
    const first = lane(link, "misty:screen");
    lane(link, "misty:screen");
    first.port.postMessage({ t: "cmd", id: 1 });
    await new Promise((resolve) => setTimeout(resolve, 40));
    expect(sentFrames()).toEqual([]);
    expect(posts()).toHaveLength(2);
  });
});
