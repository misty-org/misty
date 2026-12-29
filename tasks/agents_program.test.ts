import assert from "node:assert/strict";
import test from "node:test";
import { execFileSync } from "node:child_process";
import {
  mkdirSync,
  mkdtempSync,
  readFileSync,
  readdirSync,
  renameSync,
  rmSync,
  writeFileSync,
  chmodSync,
} from "node:fs";
import { join } from "node:path";
import { windowsArm, windowsX64 } from "./windows_workers.ts";
import { tmpdir } from "node:os";
import {
  agentsBuilds,
  cargoArgs,
  zigFor,
  stageDesktopPrograms,
  workerCommand,
} from "./agents_program.ts";

function pe(label: string, machine = 0x8664) {
  const header = Buffer.alloc(70);
  header.write("MZ");
  header.writeUInt32LE(64, 0x3c);
  header.write("PE", 64);
  header.writeUInt16LE(machine, 68);
  return Buffer.concat([header, Buffer.from(label)]);
}

test("a universal Mac build makes misty-agents for both kinds of Mac", () => {
  const builds = agentsBuilds(["build", "--target", "universal-apple-darwin"]);
  assert.equal(builds.release, true);
  assert.deepEqual(builds.targets, ["aarch64-apple-darwin", "x86_64-apple-darwin"]);
  assert.equal(builds.bundle, "universal-apple-darwin");
});

test("standalone source builds accept only supported worker targets and build modes", () => {
  for (const target of [
    windowsArm,
    windowsX64,
    "universal-apple-darwin",
    "aarch64-apple-darwin",
    "x86_64-apple-darwin",
    "x86_64-unknown-linux-musl",
    "aarch64-unknown-linux-gnu",
  ]) {
    const expected = { args: ["dev", "--target", target], offline: true };
    assert.deepEqual(workerCommand(["dev", "--offline"], target), expected);
    assert.deepEqual(workerCommand(["dev", "--offline", "--target=" + target]), expected);
  }
  assert.deepEqual(workerCommand(["build"]), { args: ["build"], offline: false });
  for (const invalid of [
    [],
    ["run"],
    ["dev", "--target"],
    ["build", "--target=../escape"],
    ["dev", "--config", "arbitrary"],
    ["dev", "--target", windowsArm, "--target", windowsX64],
  ]) {
    assert.throws(() => workerCommand(invalid));
  }
});

test("an obstructed worker destination is refused", (t) => {
  const root = mkdtempSync(join(tmpdir(), "misty-worker-stage-"));
  t.after(() => rmSync(root, { recursive: true, force: true }));
  const host = join(root, "input-host");
  writeFileSync(host, pe("next"));
  mkdirSync(join(root, "misty-agents-" + windowsX64 + ".exe"));
  assert.throws(
    () => stageDesktopPrograms(root, windowsX64, { "misty-agents": [host] }),
    /Invalid worker/,
  );
  assert.equal(readdirSync(root).length, 2);
});

test("dev builds misty-agents for this computer without optimizing", () => {
  const builds = agentsBuilds(["dev"]);
  assert.equal(builds.release, false);
  assert.equal(builds.targets.length, 1);
});

test("misty-agents is its own package, so the app never needs Zig", () => {
  const args = cargoArgs("aarch64-apple-darwin", true, true);
  assert.deepEqual(args.slice(-7), [
    "-p",
    "misty-agents",
    "--bin",
    "misty-agents",
    "--release",
    "--target",
    "aarch64-apple-darwin",
  ]);
  assert.ok(!args.includes("--features"));
  assert.ok(!cargoArgs("aarch64-apple-darwin", false, false).includes("--release"));
});

test("the build finds Zig 0.16 from ZIG, else from Homebrew's keg-only formula", () => {
  assert.equal(
    zigFor({ ZIG: "/opt/zig" }, () => "/never"),
    "/opt/zig",
  );
  assert.equal(
    zigFor({}, () => undefined),
    undefined,
  );
  assert.equal(
    zigFor({}, () => "/nowhere/zig@0.16"),
    undefined,
  );
});

test("the desktop bundle includes its worker beside its executable", () => {
  const config = JSON.parse(
    readFileSync(new URL("../desktop/src-tauri/tauri.conf.json", import.meta.url), "utf8"),
  );
  assert.deepEqual(config.bundle.externalBin, ["target/workers/misty-agents"]);
});

test("built apps can add styles while running, which the code editor needs", () => {
  const { security } = JSON.parse(
    readFileSync(new URL("../desktop/src-tauri/tauri.conf.json", import.meta.url), "utf8"),
  ).app;
  // Tauri adds a nonce to style-src otherwise, and browsers then ignore 'unsafe-inline'.
  assert.match(security.csp, /style-src 'self' 'unsafe-inline';/);
  assert.deepEqual(security.dangerousDisableAssetCspModification, ["style-src"]);
});

test("an empty or wrong-CPU worker leaves the previous one intact", () => {
  const root = mkdtempSync(join(tmpdir(), "misty-stage-"));
  try {
    const host = join(root, "host");
    const dest = join(root, "staging");
    const staged = join(dest, `misty-agents-${windowsX64}.exe`);
    const stage = (bundle = windowsX64) =>
      stageDesktopPrograms(dest, bundle, { "misty-agents": [host] });
    writeFileSync(host, pe("one"));
    stage();
    writeFileSync(host, "");
    assert.throws(() => stage(), /misty-agents/);
    writeFileSync(host, pe("wrong", 0xaa64));
    assert.throws(() => stage(), /must be a PE image/);
    writeFileSync(host, pe("two"));
    assert.throws(() => stage(windowsArm), /must be a PE image/);
    assert.deepEqual(readFileSync(staged), pe("one"));
    assert.equal(readdirSync(dest).length, 1);
    stage();
    assert.deepEqual(readFileSync(staged), pe("two"));
  } finally {
    rmSync(root, { recursive: true, force: true });
  }
});

test("Mac staging checks every architecture slice", { skip: process.platform !== "darwin" }, () => {
  const root = mkdtempSync(join(tmpdir(), "misty-lipo-"));
  try {
    const artifacts = ["arm64", "x86_64"].map((arch) => {
      const program = join(root, arch);
      execFileSync(
        "/usr/bin/clang",
        ["-target", arch + "-apple-macos14.0", "-x", "c", "-c", "-", "-o", program],
        { input: "int main(void){ return 0; }" },
      );
      chmodSync(program, 0o755);
      return program;
    });
    const workers = join(root, "workers");
    assert.throws(
      () =>
        stageDesktopPrograms(workers, "aarch64-apple-darwin", {
          "misty-agents": [artifacts[1]],
        }),
      /misty-agents must include arm64/,
    );
    assert.deepEqual(readdirSync(workers), []);
    const bundle = "universal-apple-darwin";
    stageDesktopPrograms(workers, bundle, { "misty-agents": artifacts });
    execFileSync("/usr/bin/lipo", [
      join(workers, `misty-agents-${bundle}`),
      "-verify_arch",
      "arm64",
      "x86_64",
    ]);
  } finally {
    rmSync(root, { recursive: true, force: true });
  }
});

test(
  "Linux staging checks ELF architecture, entry point and execute permissions",
  { skip: process.platform === "win32" },
  (t) => {
    const root = mkdtempSync(join(tmpdir(), "misty-elf-"));
    t.after(() => rmSync(root, { recursive: true, force: true }));
    const host = join(root, "misty-agents");
    const workers = join(root, "workers");
    function elf(machine: number, type: number) {
      const image = Buffer.alloc(64);
      image.set([0x7f, 0x45, 0x4c, 0x46, 2, 1, 1]);
      image.writeUInt16LE(type, 16);
      image.writeUInt16LE(machine, 18);
      image.writeBigUInt64LE(0x1000n, 24);
      return image;
    }
    for (const [arch, machine] of [
      ["x86_64", 62],
      ["aarch64", 183],
    ] as const) {
      for (const libc of ["gnu", "musl"]) {
        const target = arch + "-unknown-linux-" + libc;
        const stage = () => stageDesktopPrograms(workers, target, { "misty-agents": [host] });
        for (const type of [2, 3]) {
          writeFileSync(host, elf(machine, type), { mode: 0o755 });
          stage();
        }
        for (const invalid of [
          pe("windows"),
          elf(machine === 62 ? 183 : 62, 2),
          elf(machine, 1),
          elf(machine, 3).fill(0, 24),
        ]) {
          writeFileSync(host, invalid);
          assert.throws(stage, /ELF/);
        }
        writeFileSync(host, elf(machine, 3));
        chmodSync(host, 0o644);
        assert.throws(stage, /misty-agents/);
        chmodSync(host, 0o755);
        assert.deepEqual(readFileSync(join(workers, "misty-agents-" + target)), elf(machine, 3));
      }
    }
  },
);
