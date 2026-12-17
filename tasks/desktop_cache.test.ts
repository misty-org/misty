import assert from "node:assert/strict";
import { existsSync, mkdirSync, mkdtempSync, rmSync, symlinkSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import test, { type TestContext } from "node:test";
import { replaceOldBuilds } from "./replace_old_builds.ts";
import { maintainDesktopCache } from "./desktop_cache.ts";

const check = process.platform === "darwin" ? test : test.skip;

function fixture(t: TestContext) {
  const root = mkdtempSync(join(tmpdir(), "misty-cache-test-"));
  t.after(() => rmSync(root, { recursive: true, force: true }));
  const target = join(root, "target");
  const debug = join(target, "debug");
  mkdirSync(debug, { recursive: true });
  writeFileSync(join(target, "CACHEDIR.TAG"), "Signature: 8a477f597d28d172789f06886806bc55\n");
  for (const file of [
    ".cargo-lock",
    ".cargo-build-lock",
    ".cargo-artifact-lock",
    "misty-desktop",
    "misty-agents",
  ]) {
    writeFileSync(join(debug, file), "");
  }
  for (const name of [
    "incremental",
    "deps",
    "build",
    ".fingerprint",
    "misty-dev-apps/Misty.app",
    "../release",
  ]) {
    mkdirSync(join(debug, name), { recursive: true });
    writeFileSync(join(debug, name, "data"), "keep");
  }
  return { target, debug, has: (name: string) => existsSync(join(debug, name)) };
}

check("leaves small caches alone and clears incremental state first", (t) => {
  const { target, debug, has } = fixture(t);
  maintainDesktopCache(target);
  assert.ok(has("incremental/data"));
  writeFileSync(join(debug, "incremental/data"), Buffer.alloc(1024 * 1024, 42));
  maintainDesktopCache(target, undefined, 512);
  assert.ok(!has("incremental"));
  assert.ok(has("deps/data"));
});

check("over budget clears only debug compiler state and can run twice", (t) => {
  const { target, has } = fixture(t);
  maintainDesktopCache(target, undefined, 0);
  maintainDesktopCache(target, undefined, 0);
  for (const name of ["deps", "build", ".fingerprint", "incremental"]) assert.ok(!has(name));
  for (const name of [
    ".cargo-lock",
    "misty-desktop",
    "misty-agents",
    "misty-dev-apps/Misty.app/data",
    "../release/data",
  ])
    assert.ok(has(name));
});

check("skips busy builds and releases locks afterwards", (t) => {
  const { target, has } = fixture(t);
  let ran = false;
  maintainDesktopCache(target, () => {
    ran = true;
    maintainDesktopCache(target, undefined, 0);
    assert.ok(has("deps/data"));
  });
  assert.ok(ran);
  maintainDesktopCache(target, undefined, 0);
  assert.ok(!has("deps"));
});

check("skips symlinked caches and unmarked targets", (t) => {
  const { target, debug, has } = fixture(t);
  const deps = join(debug, "deps");
  rmSync(deps, { recursive: true });
  symlinkSync(join(target, "release"), deps);
  maintainDesktopCache(target, () => assert.fail("followed link"), 0);
  assert.ok(has("deps/data"));
  rmSync(deps);
  rmSync(join(target, "CACHEDIR.TAG"));
  maintainDesktopCache(target, undefined, 0);
  assert.ok(has("build/data"));
});

check(
  "startup skips a busy debug profile and still prunes stale incremental output when idle",
  (t) => {
    const { target, has } = fixture(t);
    const later = Date.now() + 60 * 60 * 1000;
    maintainDesktopCache(target, () => {
      replaceOldBuilds(target, later);
      assert.ok(has("incremental/data"));
    });
    replaceOldBuilds(target, later);
    assert.ok(!has("incremental/data"));
    assert.ok(has("deps/data"));
  },
);
