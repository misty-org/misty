import assert from "node:assert/strict";
import { createHash } from "node:crypto";
import { existsSync, mkdtempSync, readFileSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import test from "node:test";
import {
  bundleConfig,
  engineTarget,
  fetchPinned,
  readEngine,
  signArguments,
  wantsBotComputer,
} from "./bot_computer.ts";

test("every file of the engine is pinned to one version and one hash", () => {
  const engine = readEngine();
  assert.ok(engine.source.endsWith(`/v${engine.version}/`));
  for (const files of Object.values(engine.targets)) {
    assert.ok(files.msb);
    for (const { sha256 } of Object.values(files)) assert.match(sha256, /^[a-f0-9]{64}$/);
  }
  const helper = readFileSync(
    new URL("../desktop/src-tauri/vm/Cargo.toml", import.meta.url),
    "utf8",
  );
  assert.ok(
    helper.includes(`version = "=${engine.version}"`),
    "the helper is made for the same one",
  );
});

test("Intel Macs and Windows get none, and an app for both Macs brings the one for Apple silicon", () => {
  assert.equal(engineTarget("universal-apple-darwin"), "aarch64-apple-darwin");
  for (const none of ["x86_64-apple-darwin", "x86_64-pc-windows-msvc", "constructor"])
    assert.equal(engineTarget(none), undefined);
});

test("a build leaves them out until there is a system to start", () => {
  const files = (url: string, sha256: string) => ({ files: { arm64: { url, sha256 } } });
  const target = "aarch64-apple-darwin";
  const good = files("https://example.org/a.tar", "a".repeat(64));
  assert.equal(wantsBotComputer(target, files("", ""), {}), false);
  assert.equal(wantsBotComputer(target, files("https://example.org/a.tar", ""), {}), false);
  assert.equal(wantsBotComputer(target, good, {}), true);
  assert.equal(wantsBotComputer("x86_64-unknown-linux-gnu", good, {}), false);
  assert.equal(wantsBotComputer(target, files("", ""), { MISTY_BOT_COMPUTER: "1" }), true);
});

test("only msb may start virtual machines", () => {
  const signed = (name: string) => signArguments(name, `/x/${name}`, "Developer ID", true);
  assert.ok(signed("msb").includes("--entitlements"));
  for (const name of ["misty-vm", "libkrunfw.5.dylib"])
    assert.ok(!signed(name).includes("--entitlements"));
  assert.ok(signed("msb").includes("--timestamp"));
});

test("the files go where misty-agents looks for them", () => {
  assert.deepEqual(bundleConfig(["misty-vm", "msb", "libkrunfw.5.dylib"], "/w"), {
    bundle: {
      macOS: {
        files: {
          "MacOS/misty-vm": "/w/misty-vm",
          "MacOS/msb": "/w/msb",
          "Frameworks/libkrunfw.5.dylib": "/w/libkrunfw.5.dylib",
        },
      },
    },
  });
  assert.deepEqual(bundleConfig(["msb", "libkrunfw.so.5"], "/w"), {
    bundle: {
      linux: {
        appimage: {
          files: { "/usr/bin/msb": "/w/msb", "/usr/lib/misty/libkrunfw.so.5": "/w/libkrunfw.so.5" },
        },
      },
    },
  });
});

test("a file with another hash is never kept", async (t) => {
  const folder = mkdtempSync(join(tmpdir(), "misty-bot-computer-"));
  t.after(() => rmSync(folder, { recursive: true, force: true }));
  const to = join(folder, "msb");
  const right = createHash("sha256").update("right").digest("hex");
  const says = (text: string) => async () => new TextEncoder().encode(text);
  await assert.rejects(fetchPinned("https://example.org/msb", right, to, says("wrong")), /isn't/);
  assert.ok(!existsSync(to));
  await fetchPinned("https://example.org/msb", right, to, says("right"));
  await fetchPinned("https://example.org/msb", right, to, () => Promise.reject(new Error("again")));
  assert.equal(readFileSync(to, "utf8"), "right");
});
