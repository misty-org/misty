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
  tuiCargoArgs,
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

test("an obstructed TUI destination leaves the previous staged host alone", (t) => {
  const root = mkdtempSync(join(tmpdir(), "misty-worker-stage-"));
  t.after(() => rmSync(root, { recursive: true, force: true }));
  const host = join(root, "input-host");
  const tui = join(root, "input-tui");
  const installed = join(root, "misty-agents-" + windowsX64 + ".exe");
  writeFileSync(installed, pe("current"));
  writeFileSync(host, pe("next"));
  writeFileSync(tui, pe("matching"));
  mkdirSync(join(root, "misty-tui-" + windowsX64 + ".exe"));
  assert.throws(
    () =>
      stageDesktopPrograms(root, windowsX64, {
        "misty-agents": [host],
        "misty-tui": [tui],
      }),
    /Invalid worker/,
  );
  assert.deepEqual(readFileSync(installed), pe("current"));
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
    "agents",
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

test("the pinned TUI ships alongside the host on all desktop targets", () => {
  for (const target of [
    "x86_64-pc-windows-msvc",
    "x86_64-unknown-linux-gnu",
    ...agentsBuilds(["build", "-t", "universal-apple-darwin"]).targets,
  ]) {
    const args = tuiCargoArgs(target, true, true);
    assert.equal(args[1], "--locked");
    assert.match(args[3], /terminal-tui[\\/]Cargo.toml$/);
    assert.deepEqual(args.slice(-5), ["--bin", "misty-tui", "--release", "--target", target]);
  }
  const dev = tuiCargoArgs("aarch64-apple-darwin", false, false);
  assert.ok(!dev.includes("--release") && !dev.includes("--target"));
});

test("the desktop bundle includes both sidecars beside its executable", () => {
  const config = JSON.parse(
    readFileSync(new URL("../src-tauri/tauri.conf.json", import.meta.url), "utf8"),
  );
  for (const name of ["misty-agents", "misty-tui"]) {
    assert.ok(config.bundle.externalBin.includes(`target/workers/${name}`));
  }
});

test("a missing or empty TUI leaves the previous worker pair intact", () => {
  const root = mkdtempSync(join(tmpdir(), "misty-stage-"));
  try {
    const host = join(root, "host");
    const tui = join(root, "tui");
    const dest = join(root, "staging");
    const bundle = windowsX64;
    const stage = () =>
      stageDesktopPrograms(dest, bundle, { "misty-agents": [host], "misty-tui": [tui] });
    writeFileSync(host, pe("hostOne"));
    writeFileSync(tui, pe("tuiOne"));
    stage();
    writeFileSync(host, pe("hostTwo"));
    writeFileSync(tui, "");
    assert.throws(stage, /misty-tui/);
    assert.deepEqual(readFileSync(join(dest, `misty-agents-${bundle}.exe`)), pe("hostOne"));
    assert.deepEqual(readFileSync(join(dest, `misty-tui-${bundle}.exe`)), pe("tuiOne"));
    assert.equal(readdirSync(dest).length, 2);
    writeFileSync(tui, pe("wrong", 0xaa64));
    assert.throws(stage, /must be a PE image/);
    assert.throws(
      () => stageDesktopPrograms(dest, windowsArm, { "misty-agents": [host], "misty-tui": [tui] }),
      /must be a PE image/,
    );
    assert.deepEqual(readFileSync(join(dest, `misty-agents-${bundle}.exe`)), pe("hostOne"));
    writeFileSync(tui, pe("tuiTwo"));
    stage();
    assert.deepEqual(readFileSync(join(dest, `misty-agents-${bundle}.exe`)), pe("hostTwo"));
    assert.deepEqual(readFileSync(join(dest, `misty-tui-${bundle}.exe`)), pe("tuiTwo"));
  } finally {
    rmSync(root, { recursive: true, force: true });
  }
});

test(
  "Mac staging checks both architecture slices before replacing either sidecar",
  { skip: process.platform !== "darwin" },
  () => {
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
            "misty-agents": [artifacts[0]],
            "misty-tui": [artifacts[1]],
          }),
        /misty-tui must include arm64/,
      );
      assert.deepEqual(readdirSync(workers), []);
      const bundle = "universal-apple-darwin";
      stageDesktopPrograms(workers, bundle, { "misty-agents": artifacts, "misty-tui": artifacts });
      for (const name of ["misty-agents", "misty-tui"]) {
        execFileSync("/usr/bin/lipo", [
          join(workers, `${name}-${bundle}`),
          "-verify_arch",
          "arm64",
          "x86_64",
        ]);
      }
    } finally {
      rmSync(root, { recursive: true, force: true });
    }
  },
);

test(
  "Linux staging checks ELF architecture, entry point and execute permissions for both workers",
  { skip: process.platform === "win32" },
  (t) => {
    const root = mkdtempSync(join(tmpdir(), "misty-elf-"));
    t.after(() => rmSync(root, { recursive: true, force: true }));
    const host = join(root, "misty-agents");
    const tui = join(root, "misty-tui");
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
        const stage = () =>
          stageDesktopPrograms(workers, target, { "misty-agents": [host], "misty-tui": [tui] });
        writeFileSync(host, elf(machine, 2), { mode: 0o755 });
        writeFileSync(tui, elf(machine, 3), { mode: 0o755 });
        stage();
        for (const invalid of [
          pe("windows"),
          elf(machine === 62 ? 183 : 62, 2),
          elf(machine, 1),
          elf(machine, 3).fill(0, 24),
        ]) {
          writeFileSync(tui, invalid);
          assert.throws(stage, /ELF/);
        }
        writeFileSync(tui, elf(machine, 3));
        chmodSync(host, 0o644);
        assert.throws(stage, /misty-agents/);
        chmodSync(host, 0o755);
        assert.deepEqual(readFileSync(join(workers, "misty-agents-" + target)), elf(machine, 2));
        assert.deepEqual(readFileSync(join(workers, "misty-tui-" + target)), elf(machine, 3));
      }
    }
  },
);

for (const previous of [true, false]) {
  test(
    "a locked second worker rolls back " + (previous ? "an upgrade" : "a first install"),
    (t) => {
      const root = mkdtempSync(join(tmpdir(), "misty-stage-rollback-"));
      t.after(() => rmSync(root, { recursive: true, force: true }));
      const workers = join(root, "workers");
      const host = join(workers, "misty-agents-" + windowsX64 + ".exe");
      const tui = join(workers, "misty-tui-" + windowsX64 + ".exe");
      const pair = { "misty-agents": [join(root, "host")], "misty-tui": [join(root, "tui")] };
      const prepare = (version: string) => {
        for (const [name, [source]] of Object.entries(pair))
          writeFileSync(source, pe(version + name));
      };
      if (previous) {
        prepare("old");
        stageDesktopPrograms(workers, windowsX64, pair);
      }
      prepare("new");
      let blocked = false;
      assert.throws(
        () =>
          stageDesktopPrograms(workers, windowsX64, pair, (source, destination) => {
            if (destination === tui) {
              assert.deepEqual(readFileSync(host), pe("newmisty-agents"));
              blocked = true;
              throw Object.assign(new Error("TUI is open"), { code: "EBUSY" });
            }
            renameSync(source, destination);
          }),
        { code: "EBUSY" },
      );
      assert.equal(blocked, true);
      if (previous) {
        assert.deepEqual(readFileSync(host), pe("oldmisty-agents"));
        assert.deepEqual(readFileSync(tui), pe("oldmisty-tui"));
      }
      assert.equal(readdirSync(workers).length, previous ? 2 : 0);
      stageDesktopPrograms(workers, windowsX64, pair);
      assert.deepEqual(readFileSync(host), pe("newmisty-agents"));
      assert.deepEqual(readFileSync(tui), pe("newmisty-tui"));
    },
  );
}

test("rollback cannot overwrite an intervening worker publication or discard its backup", (t) => {
  const root = mkdtempSync(join(tmpdir(), "misty-concurrent-stage-"));
  t.after(() => rmSync(root, { recursive: true, force: true }));
  const workers = join(root, "workers");
  const hostName = "misty-agents-" + windowsX64 + ".exe";
  const host = join(workers, hostName);
  const tui = join(workers, "misty-tui-" + windowsX64 + ".exe");
  const pair = { "misty-agents": [join(root, "host")], "misty-tui": [join(root, "tui")] };
  writeFileSync(pair["misty-agents"][0], pe("original host"));
  writeFileSync(pair["misty-tui"][0], pe("original terminal"));
  stageDesktopPrograms(workers, windowsX64, pair);
  writeFileSync(pair["misty-agents"][0], pe("next host"));
  writeFileSync(pair["misty-tui"][0], pe("next terminal"));
  assert.throws(
    () =>
      stageDesktopPrograms(workers, windowsX64, pair, (source, destination) => {
        if (destination === tui) {
          writeFileSync(host, pe("intervening host revision"));
          throw new Error("TUI is open");
        }
        renameSync(source, destination);
      }),
    /rollback incomplete/,
  );
  assert.deepEqual(readFileSync(host), pe("intervening host revision"));
  assert.deepEqual(readFileSync(tui), pe("original terminal"));
  const recovery = readdirSync(workers).find((name) => name.startsWith(".staging-"));
  assert.ok(recovery);
  assert.deepEqual(
    readFileSync(join(workers, recovery, hostName + ".previous")),
    pe("original host"),
  );
});
