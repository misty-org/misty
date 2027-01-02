// Opt-in offline decoder check. No emulator, account, native runtime or server.
// Synthetic FFmpeg and canvas patterns only. The browser receives
// the same IPC metadata, split bytes and idle heartbeats as a desktop viewer.
import assert from "node:assert/strict";
import { test } from "node:test";
import { execFileSync } from "node:child_process";
import { mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { pathToFileURL } from "node:url";
import ts from "typescript";
import { chromium, webkit } from "@playwright/test";

function offlineViewer() {
  let script = "const modules = {}; const require = id => modules[id];";
  script +=
    'modules["@api/native/invoke"] = {invoke: (...args) => globalThis.readPacket(...args)};';
  for (const name of ["annexB", "h264SpsPictureSize", "simulatorStream"]) {
    const path = new URL("../../features/account/devices-ui/api/" + name + ".ts", import.meta.url);
    const { outputText } = ts.transpileModule(readFileSync(path, "utf8"), {
      compilerOptions: { module: ts.ModuleKind.CommonJS, target: ts.ScriptTarget.ES2022 },
    });
    script += "((exports) => {" + outputText + "})(modules['./" + name + "'] = {});";
  }
  return script + "globalThis.viewer = modules['./simulatorStream'];";
}

function syntheticVideo() {
  return execFileSync(
    "ffmpeg",
    [
      "-nostdin",
      "-hide_banner",
      "-v",
      "error",
      "-f",
      "lavfi",
      "-i",
      "testsrc2=size=160x96:rate=30",
      "-frames:v",
      "90",
      "-vcodec",
      "libx264",
      "-preset",
      "ultrafast",
      "-tune",
      "zerolatency",
      "-x264-params",
      "slices=3:keyint=30:repeat-headers=1",
      "-f",
      "h264",
      "-",
    ],
    { timeout: 10000, maxBuffer: 1024 * 1024 },
  ).toString("base64");
}

for (const engine of [chromium, webkit]) {
  test(
    engine.name() + " decodes and paints synthetic Annex B through the simulator viewer",
    async (t) => {
      const encoded = syntheticVideo();
      const script = offlineViewer();
      const browser = await engine.launch({ headless: true });
      const dir = mkdtempSync(join(tmpdir(), "misty-simulator-test-"));
      try {
        const path = join(dir, "local.html");
        writeFileSync(path, '<!doctype html><canvas width="160" height="96"></canvas>');
        const context = await browser.newContext({ offline: true });
        const page = await context.newPage();
        await page.goto(pathToFileURL(path).href);
        await page.addScriptTag({ content: script });
        const result = await page.evaluate(async (encoded) => {
          const source = Uint8Array.from(atob(encoded), (c) => c.charCodeAt(0));
          const target = {
            id: "emulator-5554",
            platform: "android_emulator",
            transportId: 42,
            state: "booted",
          };
          if (!globalThis.viewer.streamCapable(target)) return null;
          const canvas = document.querySelector("canvas").getContext("2d");
          const colors = new Set();
          let frames = 0;
          let offset = 0;
          let stream;
          let closed = 0;
          let fallback = 0;
          let unavailable = 0;
          globalThis.readPacket = async (name, args) => {
            if (name === "devices_simulator_stream_stop") {
              if (args.streamId === stream) closed++;
              return;
            }
            if (
              name !== "devices_simulator_stream" ||
              args.deviceId !== target.id ||
              args.transportId !== 42
            )
              throw new Error("Unexpected target");
            if (args.start && !stream) {
              stream = args.streamId;
              return Uint8Array.of(0, 0, 0, 160, 0, 0, 0, 96).buffer;
            }
            if (stream !== args.streamId || args.start) throw new Error("Unexpected viewer");
            if (offset >= source.length) {
              await new Promise((resolve) => setTimeout(resolve, 250));
              return new ArrayBuffer(0);
            }
            await new Promise((resolve) => setTimeout(resolve, 10));
            const bytes = source.slice(offset, offset + 2200);
            offset += bytes.length;
            return bytes.buffer;
          };
          const stop = globalThis.viewer.startSimulatorStream(target, {
            valid: () => true,
            frame: (frame) => {
              canvas.drawImage(frame, 0, 0);
              frames++;
              colors.add(canvas.getImageData(42, 48, 1, 1).data.join(","));
            },
            fallback: () => fallback++,
            unavailable: () => unavailable++,
          });
          const until = performance.now() + 5500;
          while (performance.now() < until && frames < 90 && !fallback && !unavailable)
            await new Promise((resolve) => setTimeout(resolve, 50));
          stop();
          return { frames, colors: colors.size, fallback, unavailable, closed };
        }, encoded);
        if (!result) return t.skip("This browser has no WebCodecs API.");
        assert.equal(result.fallback, 0);
        assert.equal(result.unavailable, 0);
        assert.equal(result.frames, 90);
        assert.ok(result.colors > 2);
        assert.equal(result.closed, 1);
      } finally {
        await browser.close();
        rmSync(dir, { recursive: true, force: true });
      }
    },
  );
}

for (const engine of [chromium, webkit]) {
  test(
    engine.name() + " draws synthetic JPEG frames across an iOS orientation change",
    async () => {
      const browser = await engine.launch({ headless: true });
      const dir = mkdtempSync(join(tmpdir(), "misty-ios-preview-test-"));
      try {
        const path = join(dir, "local.html");
        writeFileSync(path, '<!doctype html><canvas width="128" height="128"></canvas>');
        const context = await browser.newContext({ offline: true });
        const page = await context.newPage();
        await page.goto(pathToFileURL(path).href);
        await page.addScriptTag({ content: offlineViewer() });
        const result = await page.evaluate(async () => {
          const target = {
            id: "11111111-2222-4333-8444-555555555555",
            platform: "ios_simulator",
            supportsFramePreview: true,
            state: "booted",
          };
          const context = document.querySelector("canvas").getContext("2d");
          const frames = [];
          let stream;
          let closed = 0;
          let failed = 0;
          globalThis.readPacket = async (name, args) => {
            if (name === "devices_simulator_stream_stop") {
              if (args.streamId === stream) closed++;
              return;
            }
            if (
              name !== "devices_simulator_stream" ||
              args.deviceId !== target.id ||
              args.transportId !== null
            )
              throw new Error("Unexpected simulator target");
            if (args.start && !stream) {
              stream = args.streamId;
              return new TextEncoder().encode("ios-jpg1").buffer;
            }
            if (stream !== args.streamId || args.start) throw new Error("Unexpected viewer");
            if (frames.length >= 2) return new Promise(() => {});
            const source = document.createElement("canvas");
            source.width = frames.length ? 96 : 64;
            source.height = frames.length ? 64 : 96;
            const paint = source.getContext("2d");
            paint.fillStyle = frames.length ? "#0000ff" : "#ff0000";
            paint.fillRect(0, 0, source.width, source.height);
            const blob = await new Promise((resolve) => source.toBlob(resolve, "image/jpeg"));
            const data = new Uint8Array(await blob.arrayBuffer());
            const packet = new Uint8Array(data.length + 8);
            const header = new DataView(packet.buffer);
            header.setUint32(0, source.width);
            header.setUint32(4, source.height);
            packet.set(data, 8);
            return packet.buffer;
          };
          const stop = globalThis.viewer.startSimulatorStream(target, {
            valid: () => true,
            frame: (bitmap) => {
              context.drawImage(bitmap, 0, 0);
              const pixel = context.getImageData(16, 16, 1, 1).data;
              frames.push([bitmap.width, bitmap.height, pixel[0] > 200, pixel[2] > 200]);
            },
            fallback: () => failed++,
            unavailable: () => failed++,
          });
          const until = performance.now() + 4000;
          while (performance.now() < until && frames.length !== 2 && !failed)
            await new Promise((resolve) => setTimeout(resolve, 30));
          stop();
          return { frames, closed, failed };
        });
        assert.deepEqual(result, {
          frames: [
            [64, 96, true, false],
            [96, 64, false, true],
          ],
          closed: 1,
          failed: 0,
        });
      } finally {
        await browser.close();
        rmSync(dir, { recursive: true, force: true });
      }
    },
  );
}
