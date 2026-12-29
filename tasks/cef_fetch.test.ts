import assert from "node:assert/strict";
import { createHash } from "node:crypto";
import { mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { test } from "node:test";
import {
  ensureCefDistribution,
  isCefInstalled,
  readCefManifest,
  resolveCefPlatform,
  STAMP_FILE,
  type CefManifest,
} from "./cef_fetch.ts";

test("resolveCefPlatform maps all six desktop OS/arch and Cargo triples", () => {
  assert.equal(resolveCefPlatform("darwin", "arm64"), "macosarm64");
  assert.equal(resolveCefPlatform("darwin", "x64"), "macosx64");
  assert.equal(resolveCefPlatform("win32", "x64"), "windows64");
  assert.equal(resolveCefPlatform("win32", "arm64"), "windowsarm64");
  assert.equal(resolveCefPlatform("linux", "x64"), "linux64");
  assert.equal(resolveCefPlatform("linux", "arm64"), "linuxarm64");
  assert.equal(resolveCefPlatform("darwin", "arm64", "x86_64-pc-windows-msvc"), "windows64");
  assert.equal(resolveCefPlatform("darwin", "arm64", "aarch64-unknown-linux-gnu"), "linuxarm64");
  assert.throws(() => resolveCefPlatform("darwin", "arm64", "wasm32-unknown-unknown"));
});

test("manifest declares all six desktop targets with 64-hex SHA-256 hashes", () => {
  const manifest = readCefManifest();
  assert.equal(manifest.codecs.proprietaryCodecs, true);
  assert.equal(manifest.codecs.ffmpegBranding, "Chrome");
  for (const key of [
    "macosarm64",
    "macosx64",
    "windows64",
    "windowsarm64",
    "linux64",
    "linuxarm64",
  ] as const) {
    const asset = manifest.platforms[key];
    assert.ok(asset, `missing ${key}`);
    assert.match(asset.sha256, /^[0-9a-f]{64}$/);
    assert.ok(asset.archive.includes(key));
  }
});

test("ensureCefDistribution verifies SHA-256, writes archive.json + stamp, and skips on second run", async () => {
  const root = mkdtempSync(join(tmpdir(), "misty-cef-fetch-test-"));
  try {
    const payload = Buffer.from("fake-cef-minimal-tar-bz2-bytes");
    const sha256 = createHash("sha256").update(payload).digest("hex");
    const sha1 = createHash("sha1").update(payload).digest("hex");
    const archive = "cef_binary_158.0.7+g8900448+chromium-158.0.8127.108_macosarm64_minimal.tar.bz2";
    const manifest: CefManifest = {
      version: "158.0.7+g8900448+chromium-158.0.8127.108",
      cefCrateVersion: "158.1.1",
      source: "test",
      codecs: { proprietaryCodecs: true, ffmpegBranding: "Chrome", widevineHooks: true, hevc: true },
      platforms: {
        macosarm64: { cargoTarget: "aarch64-apple-darwin", archive, url: "https://example.invalid/cef.tar.bz2", sha256 },
        macosx64: { cargoTarget: "x86_64-apple-darwin", archive, url: "https://example.invalid/cef.tar.bz2", sha256 },
        windows64: { cargoTarget: "x86_64-pc-windows-msvc", archive, url: "https://example.invalid/cef.tar.bz2", sha256 },
        windowsarm64: { cargoTarget: "aarch64-pc-windows-msvc", archive, url: "https://example.invalid/cef.tar.bz2", sha256 },
        linux64: { cargoTarget: "x86_64-unknown-linux-gnu", archive, url: "https://example.invalid/cef.tar.bz2", sha256 },
        linuxarm64: { cargoTarget: "aarch64-unknown-linux-gnu", archive, url: "https://example.invalid/cef.tar.bz2", sha256 },
      },
    };
    const destDir = join(root, "cef");
    let downloads = 0;

    const first = await ensureCefDistribution({
      target: "macosarm64",
      destDir,
      manifest,
      downloadFn: async (_url, dest) => {
        downloads += 1;
        writeFileSync(dest, payload);
      },
      extractFn: (_archivePath, extractDir) => {
        const inner = join(extractDir, "cef_binary_158.0.7_macosarm64_minimal");
        mkdirSync(join(inner, "Release", "Chromium Embedded Framework.framework"), { recursive: true });
        mkdirSync(join(inner, "include"), { recursive: true });
        mkdirSync(join(inner, "cmake"), { recursive: true });
        mkdirSync(join(inner, "libcef_dll"), { recursive: true });
        writeFileSync(join(inner, "CMakeLists.txt"), "ok");
        writeFileSync(join(inner, "CREDITS.html"), "ok");
      },
    });

    assert.equal(first.downloaded, true);
    assert.equal(downloads, 1);
    assert.equal(isCefInstalled(destDir, manifest.platforms.macosarm64), true);
    assert.equal(readFileSync(join(destDir, STAMP_FILE), "utf8").trim(), sha256);
    assert.equal(readFileSync(join(destDir, "CMakeLists.txt"), "utf8"), "ok");
    const meta = JSON.parse(readFileSync(join(destDir, "archive.json"), "utf8"));
    assert.deepEqual(meta, { type: "minimal", name: archive, sha1 });

    // Second invocation must be a no-op.
    const second = await ensureCefDistribution({
      target: "macosarm64",
      destDir,
      manifest,
      downloadFn: async () => {
        downloads += 1;
      },
      extractFn: () => {
        throw new Error("should not extract again");
      },
    });
    assert.equal(second.downloaded, false);
    assert.equal(downloads, 1);

    // Tampered download must reject before touching destDir.
    await assert.rejects(
      ensureCefDistribution({
        target: "macosarm64",
        destDir,
        force: true,
        manifest,
        downloadFn: async (_url, dest) => {
          writeFileSync(dest, Buffer.from("tampered-bytes"));
        },
        extractFn: () => {
          throw new Error("should never extract tampered archive");
        },
      }),
      /SHA-256 mismatch/,
    );
    assert.equal(readFileSync(join(destDir, "CMakeLists.txt"), "utf8"), "ok");
  } finally {
    rmSync(root, { recursive: true, force: true });
  }
});
