import assert from "node:assert/strict";
import { execFileSync } from "node:child_process";
import {
  chmodSync,
  copyFileSync,
  mkdirSync,
  mkdtempSync,
  readdirSync,
  readFileSync,
  rmSync,
  statSync,
  symlinkSync,
  writeFileSync,
} from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { test } from "node:test";
import { prepareDevelopmentBundle } from "./dev_app_bundle.ts";
import { installDevelopmentPrograms } from "./agents_program.ts";

// Only Mach-O headers are needed for lipo. Nothing is linked, signed or run.
function object(path: string, value = 0, arch = "arm64") {
  execFileSync(
    "/usr/bin/clang",
    ["-target", arch + "-apple-macos14.0", "-x", "c", "-c", "-", "-o", path],
    {
      input: `int worker(void) { return ${value}; }`,
    },
  );
  chmodSync(path, 0o755);
}

function fixture(root: string) {
  const workers = join(root, "workers");
  const binary = join(root, "misty-desktop");
  const host = join(workers, "misty-agents-aarch64-apple-darwin");
  const tui = join(workers, "misty-tui-aarch64-apple-darwin");
  mkdirSync(workers);
  object(binary);
  object(host, 1);
  object(tui, 2);
  return { binary, workers, host, tui };
}

test(
  "development refresh never follows a linked app directory",
  { skip: process.platform !== "darwin" },
  () => {
    const root = mkdtempSync(join(tmpdir(), "misty dev link "));
    try {
      const { binary, workers } = fixture(root);
      symlinkSync(workers, join(root, "misty-dev-apps"));
      assert.throws(
        () => prepareDevelopmentBundle(binary, workers),
        /Invalid development directory/,
      );
      assert.deepEqual(readdirSync(workers).sort(), [
        "misty-agents-aarch64-apple-darwin",
        "misty-tui-aarch64-apple-darwin",
      ]);
    } finally {
      rmSync(root, { recursive: true, force: true });
    }
  },
);

test(
  "a universal Mac desktop uses the staged two-slice pair",
  { skip: process.platform !== "darwin" },
  () => {
    const root = mkdtempSync(join(tmpdir(), "misty dev universal "));
    try {
      const { binary, workers, host } = fixture(root);
      const other = join(root, "intel");
      object(other, 7, "x86_64");
      execFileSync("/usr/bin/lipo", ["-create", "-output", binary, host, other]);
      for (const name of ["misty-agents", "misty-tui"]) {
        copyFileSync(binary, join(workers, name + "-universal-apple-darwin"));
      }
      installDevelopmentPrograms(binary, workers);
      for (const name of ["misty-agents", "misty-tui"]) {
        execFileSync("/usr/bin/lipo", [join(root, name), "-verify_arch", "arm64", "x86_64"]);
      }
    } finally {
      rmSync(root, { recursive: true, force: true });
    }
  },
);

test(
  "the dev app bundle keeps its metadata and its own executable copy across reloads",
  {
    skip: process.platform !== "darwin",
  },
  () => {
    const root = mkdtempSync(join(tmpdir(), "misty dev bundle "));
    try {
      const { binary, workers, host, tui } = fixture(root);
      const app = prepareDevelopmentBundle(binary, workers);
      const localHost = join(root, "misty-agents");
      const localTui = join(root, "misty-tui");
      assert.deepEqual(readFileSync(localHost), readFileSync(host));
      assert.deepEqual(readFileSync(localTui), readFileSync(tui));
      const initialHost = statSync(localHost).ino;
      assert.equal(app.bundle, join(root, "misty-dev-apps/Misty.app"));
      assert.notEqual(statSync(app.executable).ino, statSync(binary).ino);
      const info = JSON.parse(
        execFileSync(
          "/usr/bin/plutil",
          ["-convert", "json", "-o", "-", join(app.bundle, "Contents/Info.plist")],
          { encoding: "utf8" },
        ),
      );
      assert.equal(info.CFBundleName, "Misty");
      assert.equal(info.CFBundleDisplayName, "Misty");
      assert.equal(info.CFBundleIdentifier, "com.mistysys.desktop");
      assert.equal(info.CFBundleExecutable, "misty-desktop");
      assert.ok(info.NSMicrophoneUsageDescription);
      assert.ok(info.NSCameraUsageDescription);
      assert.ok(statSync(join(app.bundle, "Contents/Resources/icon.icns")).size > 0);
      object(binary, 3);
      object(tui, 4);
      assert.deepEqual(prepareDevelopmentBundle(binary, workers), app);
      assert.deepEqual(readFileSync(app.executable), readFileSync(binary));
      assert.deepEqual(readFileSync(localTui), readFileSync(tui));
      assert.equal(statSync(localHost).ino, initialHost);
      const stale = `${app.executable}.99999.tmp`;
      writeFileSync(stale, "partial");
      for (const file of ["misty-agents", "misty-tui"]) {
        writeFileSync(join(app.bundle, "Contents/MacOS", file), "stale nested copy");
      }
      writeFileSync(localTui, "");
      prepareDevelopmentBundle(binary, workers);
      assert.deepEqual(readFileSync(localTui), readFileSync(tui));
      assert.deepEqual(readdirSync(join(app.bundle, "Contents/MacOS")), ["misty-desktop"]);
    } finally {
      rmSync(root, { recursive: true, force: true });
    }
  },
);

test(
  "a missing, linked or wrong-CPU TUI never installs a mismatched Mac host",
  { skip: process.platform !== "darwin" },
  () => {
    const root = mkdtempSync(join(tmpdir(), "misty dev workers "));
    try {
      const { binary, workers, host, tui } = fixture(root);
      const install = () => installDevelopmentPrograms(binary, workers);
      install();
      const previous = readFileSync(host);
      const localHost = join(root, "misty-agents");
      const localTui = join(root, "misty-tui");
      object(host, 8);
      object(tui, 9, "x86_64");
      copyFileSync(tui, join(workers, "misty-tui-x86_64-apple-darwin"));
      assert.throws(install, /misty-tui must include arm64/);
      rmSync(tui);
      assert.throws(install, /misty-tui-aarch64/);
      symlinkSync(host, tui);
      assert.throws(install, /misty-tui is missing or invalid/);
      rmSync(tui);
      object(tui, 10);
      rmSync(localTui);
      symlinkSync(host, localTui);
      assert.throws(install, /Invalid worker/);
      assert.deepEqual(readFileSync(localHost), previous);
      assert.deepEqual(readdirSync(root).sort(), [
        "misty-agents",
        "misty-desktop",
        "misty-tui",
        "workers",
      ]);
    } finally {
      rmSync(root, { recursive: true, force: true });
    }
  },
);
