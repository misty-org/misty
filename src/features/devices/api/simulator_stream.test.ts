import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { annexB, type AccessUnit } from "./annex_b";
import { startSimulatorStream, streamCapable } from "./simulator_stream";
import type { SimulatorDevice } from "./simulators_api";

const invoke = vi.hoisted(() => vi.fn());
vi.mock("@/native/invoke", () => ({ invoke }));

const device: SimulatorDevice = {
  platform: "android_emulator",
  id: "emulator-5554",
  name: "Emulator",
  runtime: "android",
  state: "booted",
  transportId: 42,
};
// Synthetic libx264 SPS for a cropped 1080 x 1920 picture.
const sps = [
  103, 66, 192, 40, 218, 1, 16, 15, 30, 95, 1, 16, 0, 0, 3, 0, 16, 0, 0, 3, 3, 40, 241, 131, 42,
];
const pps = [0x68, 0xa0];
const picture = [0x65, 0x80, 8];
const secondSlice = [0x65, 0x40, 4];
const delta = [0x41, 0x80, 1];
const start = [0, 0, 0, 1];
const short = [0, 0, 1];
const packet = Uint8Array.from([
  ...start,
  ...sps,
  ...short,
  ...pps,
  ...short,
  ...picture,
  ...start,
  ...secondSlice,
  ...short,
  ...delta,
]);
const header = Uint8Array.from([0, 0, 4, 56, 0, 0, 7, 128]).buffer;
const opts = () => ({
  valid: vi.fn(() => true),
  frame: vi.fn(),
  fallback: vi.fn(),
  unavailable: vi.fn(),
});
const frame = (height = 1920) =>
  ({
    displayWidth: 1080,
    displayHeight: height,
    codedWidth: 1080,
    codedHeight: height,
    close: vi.fn(),
  }) as unknown as VideoFrame;

let decoder: VideoDecoderInit;
const configure = vi.fn();
const decode = vi.fn();
const close = vi.fn();
beforeEach(() => {
  vi.useFakeTimers();
  invoke
    .mockReset()
    .mockImplementation((name) =>
      name === "devices_simulator_stream_stop" ? Promise.resolve() : new Promise(() => {}),
    );
  vi.stubGlobal(
    "VideoDecoder",
    class {
      constructor(handlers: VideoDecoderInit) {
        decoder = handlers;
      }
      configure = configure;
      decode = decode;
      close = close;
      decodeQueueSize = 0;
    },
  );
  vi.stubGlobal(
    "EncodedVideoChunk",
    class {
      constructor(readonly config: EncodedVideoChunkInit) {}
    },
  );
});
afterEach(() => {
  vi.useRealTimers();
  vi.unstubAllGlobals();
  vi.clearAllMocks();
});

it("reassembles split start codes, parameter sets and multi-slice pictures across every pipe boundary", () => {
  for (let n = 1; n <= packet.length; n++) {
    const frames: AccessUnit[] = [];
    const parser = annexB((frame) => frames.push(frame));
    for (let i = 0; i < packet.length; i += n) parser.push(packet.slice(i, i + n));
    parser.drain();
    expect(frames).toEqual([
      {
        key: true,
        codec: "avc1.42c028",
        data: Uint8Array.from([
          ...start,
          ...sps,
          ...start,
          ...pps,
          ...start,
          ...picture,
          ...start,
          ...secondSlice,
        ]),
      },
      { key: false, codec: "avc1.42c028", data: Uint8Array.from([...start, ...delta]) },
    ]);
  }
});

it("rejects oversized buffers, absent config, truncated pictures and non-video stdout", () => {
  for (const bytes of [
    new Uint8Array(65537),
    Uint8Array.of(69, 82, 82),
    Uint8Array.from([...start, ...picture]),
    Uint8Array.from([...start, 0x65]),
  ]) {
    const reader = annexB(vi.fn());
    expect(() => {
      reader.push(bytes);
      reader.drain();
    }).toThrow();
  }
  const reader = annexB(vi.fn());
  const bytes = new Uint8Array(65536).fill(0xff);
  reader.push(Uint8Array.from([...start, ...sps]));
  expect(() => {
    for (let n = 0; n < 64; n++) reader.push(bytes);
  }).toThrow();
});

it("requires a running local virtual transport and a decoder", () => {
  expect(streamCapable(device)).toBe(true);
  for (const invalid of [
    { id: "emulator-99999" },
    { id: "127.0.0.1:5555" },
    { hostDeviceId: "other" },
    { state: "offline" },
    { transportId: 0 },
    { transportId: undefined },
    { transportId: 3.2 },
    { platform: "android_physical" as const },
    { platform: "ios_simulator" as const },
  ]) {
    const selected = { ...device, ...invalid };
    expect(streamCapable(selected)).toBe(false);
    startSimulatorStream(selected, opts());
  }
  vi.stubGlobal("VideoDecoder", undefined);
  expect(streamCapable(device)).toBe(false);
  expect(invoke).not.toHaveBeenCalled();
});

it("opens once, waits for the next packet, releases every frame and drops stale output", async () => {
  const options = opts();
  invoke.mockResolvedValueOnce(header).mockResolvedValueOnce(packet.buffer);
  const stop = startSimulatorStream(device, options);
  await vi.advanceTimersByTimeAsync(90);
  const common = { deviceId: device.id, transportId: 42, streamId: expect.any(String) };
  expect(invoke.mock.calls).toEqual(
    [true, false, false].map((start) => ["devices_simulator_stream", { ...common, start }]),
  );
  expect(configure).toHaveBeenCalledExactlyOnceWith({
    codec: "avc1.42c028",
    optimizeForLatency: true,
  });
  expect(decode.mock.calls.map(([chunk]) => chunk.config.type)).toEqual(["key", "delta"]);
  const f = frame();
  decoder.output(f);
  expect(f.close).toHaveBeenCalledOnce();
  expect(options.frame).toHaveBeenCalledExactlyOnceWith(f);
  options.valid.mockReturnValue(false);
  const stale = frame();
  decoder.output(stale);
  expect(stale.close).toHaveBeenCalledOnce();
  expect(options.frame).toHaveBeenCalledOnce();
  stop();
  expect(close).toHaveBeenCalledOnce();
  expect(invoke).toHaveBeenCalledTimes(4);
  expect(invoke).toHaveBeenLastCalledWith("devices_simulator_stream_stop", {
    streamId: invoke.mock.calls[0][1].streamId,
  });
  expect(options.fallback).not.toHaveBeenCalled();
});

it.each(["geometry", "unsupported", "silence", "malformed"])(
  "releases the decoder and uses pinned stills on %s",
  async (reason) => {
    const options = opts();
    invoke.mockResolvedValueOnce(header);
    if (reason === "malformed") invoke.mockResolvedValueOnce(Uint8Array.of(11, 32, 11).buffer);
    const stop = startSimulatorStream(device, options);
    await vi.advanceTimersByTimeAsync(reason === "silence" ? 4001 : 1);
    if (reason === "geometry") {
      const bad = frame(40000);
      decoder.output(bad);
      expect(bad.close).toHaveBeenCalledOnce();
    }
    if (reason === "unsupported") decoder.error(new DOMException());
    stop();
    expect(options.fallback).toHaveBeenCalledOnce();
    expect(close).toHaveBeenCalledOnce();
    expect(options.frame).not.toHaveBeenCalled();
    expect(options.unavailable).not.toHaveBeenCalled();
  },
);

it("never retries an unverified target as a still or another device", async () => {
  for (const header of [
    new ArrayBuffer(5),
    new ArrayBuffer(8),
    new Uint8Array(8).fill(255).buffer,
  ]) {
    const options = opts();
    invoke.mockResolvedValueOnce(header);
    startSimulatorStream(device, options);
    await vi.advanceTimersByTimeAsync(0);
    expect(options.unavailable).toHaveBeenCalledOnce();
    expect(options.fallback).not.toHaveBeenCalled();
  }
  expect(configure).not.toHaveBeenCalled();
});

it("handles Tauri byte arrays and revokes a silent outstanding read on session change", async () => {
  const options = { ...opts(), invalidated: vi.fn() };
  invoke
    .mockResolvedValueOnce(Array.from(new Uint8Array(header)))
    .mockResolvedValueOnce(Array.from(packet));
  startSimulatorStream(device, options);
  await vi.advanceTimersByTimeAsync(100);
  expect(decode).toHaveBeenCalledTimes(2);
  options.valid.mockReturnValue(false);
  await vi.advanceTimersByTimeAsync(500);
  expect(close).toHaveBeenCalledOnce();
  expect(options.invalidated).toHaveBeenCalledOnce();
  expect(options.fallback).not.toHaveBeenCalled();
  expect(invoke).toHaveBeenLastCalledWith("devices_simulator_stream_stop", {
    streamId: invoke.mock.calls[0][1].streamId,
  });
});

it.each([
  ["truncated", [103, 66, 192, 40]],
  [
    "different display",
    [103, 66, 192, 11, 218, 10, 54, 192, 68, 0, 0, 3, 0, 4, 0, 0, 3, 0, 202, 60, 80, 170, 128],
  ],
  [
    "8192 pixels wide",
    [103, 66, 192, 51, 218, 0, 32, 14, 192, 68, 0, 0, 3, 0, 4, 0, 0, 3, 0, 202, 60, 96, 202, 128],
  ],
] as const)("rejects %s SPS before submitting video to the decoder", async (_, config) => {
  const options = opts();
  const bytes = Uint8Array.from([...start, ...config, ...start, ...pps, ...start, ...picture]);
  invoke.mockResolvedValueOnce(header).mockResolvedValueOnce(bytes.buffer);
  startSimulatorStream(device, options);
  await vi.advanceTimersByTimeAsync(100);
  expect(options.fallback).toHaveBeenCalledOnce();
  expect(configure).not.toHaveBeenCalled();
  expect(decode).not.toHaveBeenCalled();
});

it("keeps idle heartbeats out of the decoder and continues on the same stream", async () => {
  const options = opts();
  invoke
    .mockResolvedValueOnce(header)
    .mockResolvedValueOnce(new ArrayBuffer(0))
    .mockResolvedValueOnce(packet.buffer);
  const stop = startSimulatorStream(device, options);
  await vi.advanceTimersByTimeAsync(90);
  expect(decode).toHaveBeenCalledTimes(2);
  expect(options.fallback).not.toHaveBeenCalled();
  expect(new Set(invoke.mock.calls.map(([, args]) => args.streamId)).size).toBe(1);
  stop();
});

const ios: SimulatorDevice = {
  platform: "ios_simulator",
  id: "A1111111-2222-4333-8444-555555555555",
  name: "Test",
  runtime: "iOS",
  state: "booted",
  supportsFramePreview: true,
};
const jpegHeader = () => Uint8Array.from("ios-jpg1", (v) => v.charCodeAt(0)).buffer;
const jpegPacket = () => Uint8Array.of(0, 0, 0, 1, 0, 0, 0, 2, 255, 216, 25, 255, 217).buffer;

it("requires iOS capability, local simulator UDID, foreground state and image decoding", () => {
  vi.stubGlobal("createImageBitmap", undefined);
  expect(streamCapable(ios)).toBe(false);
  vi.stubGlobal("createImageBitmap", vi.fn());
  vi.stubGlobal("VideoDecoder", undefined);
  expect(streamCapable(ios)).toBe(true);
  for (const patch of [
    { id: "booted" },
    { id: device.id },
    { supportsFramePreview: undefined },
    { state: "shutdown" },
    { hostDeviceId: "external" },
    { transportId: 4 },
    { platform: "ios_physical" as const },
  ]) {
    expect(streamCapable({ ...ios, ...patch })).toBe(false);
  }
  expect(invoke).not.toHaveBeenCalled();
});
it("consumes a single iOS bitmap at a time and discards an image that finishes after stop", async () => {
  const options = opts();
  const bitmap = { width: 1, height: 2, close: vi.fn() };
  let complete!: (frame: typeof bitmap) => void;
  const decodeImage = vi
    .fn()
    .mockResolvedValueOnce(bitmap)
    .mockImplementationOnce(
      () =>
        new Promise((resolve) => {
          complete = resolve;
        }),
    );
  vi.stubGlobal("createImageBitmap", decodeImage);
  invoke
    .mockResolvedValueOnce(jpegHeader())
    .mockResolvedValueOnce(jpegPacket())
    .mockResolvedValueOnce(jpegPacket());
  const stop = startSimulatorStream(ios, options);
  await vi.advanceTimersByTimeAsync(100);
  expect(invoke.mock.calls).toEqual(
    [true, false, false].map((start) => [
      "devices_simulator_stream",
      {
        deviceId: ios.id,
        streamId: expect.any(String),
        transportId: null,
        start,
      },
    ]),
  );
  expect(decodeImage.mock.calls[0][0].type).toBe("image/jpeg");
  expect(bitmap.close).toHaveBeenCalledOnce();
  expect(options.frame).toHaveBeenCalledExactlyOnceWith(bitmap);
  stop();
  complete(bitmap);
  await vi.advanceTimersByTimeAsync(6200);
  expect(bitmap.close).toHaveBeenCalledTimes(2);
  expect(options.frame).toHaveBeenCalledOnce();
  expect(options.unavailable).not.toHaveBeenCalled();
  expect(options.fallback).not.toHaveBeenCalled();
  expect(invoke).toHaveBeenCalledTimes(4);
});
it.each(["format", "geometry", "identity", "timeout", "decoder"])(
  "closes the iOS viewer on %s failure",
  async (reason) => {
    const options = opts();
    const decodeImage = vi.fn().mockRejectedValue(new Error("Unsupported JPEG"));
    vi.stubGlobal("createImageBitmap", decodeImage);
    invoke.mockResolvedValueOnce(reason === "identity" ? header : jpegHeader());
    const bytes = new Uint8Array(jpegPacket());
    if (reason === "format") bytes[8] = 4;
    if (reason === "geometry") bytes[1] = 1;
    if (reason !== "identity" && reason !== "timeout") invoke.mockResolvedValueOnce(bytes.buffer);
    startSimulatorStream(ios, options);
    await vi.advanceTimersByTimeAsync(6100);
    expect(options.frame).not.toHaveBeenCalled();
    expect(decodeImage).toHaveBeenCalledTimes(reason === "decoder" ? 1 : 0);
    expect(options.fallback).toHaveBeenCalledTimes(reason === "decoder" ? 1 : 0);
    expect(options.unavailable).toHaveBeenCalledTimes(reason === "decoder" ? 0 : 1);
    expect(invoke).toHaveBeenLastCalledWith("devices_simulator_stream_stop", {
      streamId: invoke.mock.calls[0][1].streamId,
    });
  },
);
it("ignores empty iOS idle heartbeats without dropping the preview", async () => {
  const options = opts();
  const bitmap = { width: 1, height: 2, close: vi.fn() };
  vi.stubGlobal("createImageBitmap", vi.fn().mockResolvedValue(bitmap));
  invoke
    .mockResolvedValueOnce(jpegHeader())
    .mockResolvedValueOnce(new ArrayBuffer(0))
    .mockResolvedValueOnce(jpegPacket());
  const stop = startSimulatorStream(ios, options);
  await vi.advanceTimersByTimeAsync(100);
  expect(options.frame).toHaveBeenCalledExactlyOnceWith(bitmap);
  expect(options.unavailable).not.toHaveBeenCalled();
  stop();
});
