// Adapted from Orca emulator-pane/streaming/use-emulator-{video,frame}-stream.ts.
// MIT © 2026 Lovecast Inc. See NOTICE.
import { invoke } from "@/native/invoke";
import { annexB } from "./annex_b";
import { parseH264SpsPictureSize } from "./h264_sps_picture_size";
import type { SimulatorDevice } from "./simulators_api";

type Options = {
  valid: () => boolean;
  frame: (frame: VideoFrame | ImageBitmap) => void;
  fallback: () => void;
  unavailable: () => void;
  invalidated?: () => void;
};

// Some Tauri webviews deliver ipc::Response as a JSON byte array.
function binary(raw: unknown, limit: number) {
  if (raw instanceof ArrayBuffer && raw.byteLength <= limit) return new Uint8Array(raw);
  if (
    Array.isArray(raw) &&
    raw.length <= limit &&
    raw.every((value) => Number.isInteger(value) && value >= 0 && value <= 255)
  )
    return Uint8Array.from(raw);
}

export function isPreviewTarget(device: SimulatorDevice) {
  if (device.hostDeviceId || device.state !== "booted") return false;
  if (device.platform === "ios_simulator")
    return (
      device.supportsFramePreview === true &&
      device.transportId === undefined &&
      /^[0-9a-f]{8}-(?:[0-9a-f]{4}-){3}[0-9a-f]{12}$/i.test(device.id)
    );
  return (
    device.platform === "android_emulator" &&
    /^emulator-[1-9]\d{0,4}$/.test(device.id) &&
    Number(device.id.slice(9)) <= 65535 &&
    Number.isInteger(device.transportId) &&
    (device.transportId ?? 0) > 0 &&
    (device.transportId ?? 0) <= 0xffffffff
  );
}
export function streamCapable(device: SimulatorDevice) {
  if (!isPreviewTarget(device)) return false;
  return device.platform === "ios_simulator"
    ? typeof createImageBitmap === "function"
    : typeof VideoDecoder === "function" && typeof EncodedVideoChunk === "function";
}

export function startSimulatorStream(device: SimulatorDevice, options: Options) {
  const streamId = crypto.randomUUID();
  const target = { deviceId: device.id, transportId: device.transportId ?? null, streamId };
  let disposed = false;
  let opened = false;
  let decoder: VideoDecoder | undefined;
  let scopeTimer: number | undefined;
  let drain: number | undefined;
  let firstFrame: number | undefined;
  function stop() {
    if (disposed) return;
    disposed = true;
    window.clearInterval(scopeTimer);
    window.clearTimeout(drain);
    window.clearTimeout(firstFrame);
    if (decoder && decoder.state !== "closed") decoder.close();
    if (opened) void invoke("devices_simulator_stream_stop", { streamId }).catch(() => {});
  }
  function current() {
    if (disposed) return false;
    const valid = options.valid();
    if (valid && !document.hidden) return true;
    stop();
    if (!valid) options.invalidated?.();
    return false;
  }
  function fail(fallback: boolean) {
    if (!current()) return;
    stop();
    if (fallback) options.fallback();
    else options.unavailable();
  }
  // Orca's iOS frame stream uses one JPEG per message. Keep ownership of
  // one decoded bitmap at a time, without object URLs or retained frames.
  async function iosFrames() {
    firstFrame = window.setTimeout(() => fail(false), 6000);
    while (current()) {
      const bytes = binary(
        await invoke("devices_simulator_stream", { ...target, start: false }),
        4 * 1024 * 1024 + 8,
      );
      if (!current()) return;
      if (!bytes) return fail(false);
      if (!bytes.length) continue;
      if (
        bytes.length < 12 ||
        bytes[8] !== 0xff ||
        bytes[9] !== 0xd8 ||
        bytes.at(-2) !== 0xff ||
        bytes.at(-1) !== 0xd9
      )
        return fail(false);
      const view = new DataView(bytes.buffer);
      const width = view.getUint32(0);
      const height = view.getUint32(4);
      if (!width || !height || width > 4096 || height > 4096 || width * height > 8388608)
        return fail(false);
      try {
        const frame = await createImageBitmap(
          new Blob([bytes.subarray(8)], { type: "image/jpeg" }),
        );
        try {
          if (!current()) return;
          if (frame.width !== width || frame.height !== height) return fail(false);
          options.frame(frame);
          window.clearTimeout(firstFrame);
        } finally {
          frame.close();
        }
      } catch {
        return fail(true);
      }
    }
  }
  async function stream() {
    if (!current() || !streamCapable(device)) return;
    opened = true;
    // No frame may arrive while the virtual display is idle. Keep ownership
    // revocation responsive even during a pending native read.
    scopeTimer = window.setInterval(current, 500);
    const header = binary(
      await invoke("devices_simulator_stream", {
        ...target,
        start: true,
      }),
      8,
    );
    if (!current()) return;
    if (header?.byteLength !== 8) return fail(false);
    if (device.platform === "ios_simulator") {
      if (new TextDecoder().decode(header) !== "ios-jpg1") return fail(false);
      return iosFrames();
    }
    const view = new DataView(header.buffer);
    const width = view.getUint32(0);
    const height = view.getUint32(4);
    if (!width || !height || width > 4096 || height > 4096 || width * height > 8388608)
      return fail(false);
    const matchesDisplay = (w: number, h: number) =>
      (w === width && h === height) || (w === height && h === width);
    const fallback = () => fail(true);
    let configured: string | undefined;
    let index = 0;
    let displayed = false;
    try {
      const output = (frame: VideoFrame) => {
        try {
          if (!current()) return;
          const w = frame.displayWidth;
          const h = frame.displayHeight;
          if (
            !matchesDisplay(w, h) ||
            frame.codedWidth > 4096 ||
            frame.codedHeight > 4096 ||
            frame.codedWidth * frame.codedHeight > 8388608
          )
            return fallback();
          options.frame(frame);
          window.clearTimeout(firstFrame);
          displayed = true;
        } catch {
          fallback();
        } finally {
          frame.close();
        }
      };
      const active = new VideoDecoder({ output, error: fallback });
      decoder = active;
      const packets = annexB(({ codec, data, key }) => {
        if (!current()) return;
        if (key) {
          const size = parseH264SpsPictureSize(data);
          if (!size || !matchesDisplay(size.width, size.height)) return fallback();
        }
        if (configured !== codec) {
          if (!key) return;
          active.configure({ codec, optimizeForLatency: true });
          configured = codec;
        }
        // Do not grow a backlog or drop reference frames and keep decoding.
        if (active.decodeQueueSize >= 8) return fallback();
        active.decode(
          new EncodedVideoChunk({
            type: key ? "key" : "delta",
            data,
            timestamp: index++ * 16667,
          }),
        );
      });
      firstFrame = window.setTimeout(fallback, 4000);
      while (current()) {
        const bytes = binary(
          await invoke("devices_simulator_stream", {
            ...target,
            start: false,
          }),
          65536,
        );
        if (!current()) return;
        if (!bytes) return fail(false);
        if (!bytes.length) continue; // Idle display heartbeat, never sent to WebCodecs.
        window.clearTimeout(drain);
        packets.push(bytes);
        if (disposed) return;
        drain = window.setTimeout(() => {
          if (!current()) return;
          try {
            packets.drain();
          } catch {
            fallback();
          }
        }, 70);
      }
    } catch {
      // Unsupported encoders and WebCodecs implementations can use the
      // existing slow preview, still pinned to this exact verified transport.
      fail(!displayed);
    }
  }
  void stream().catch(() => fail(false));
  return stop;
}
