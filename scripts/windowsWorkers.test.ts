import assert from "node:assert/strict";
import { createHash } from "node:crypto";
import { existsSync, mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { dirname, join } from "node:path";
import test from "node:test";
import { fileURLToPath } from "node:url";
import { workerBuild, windowsX64, windowsArm } from "./windowsWorkers.ts";
import { cargoArgs } from "./agentsProgram.ts";
import { windowsResources } from "./windowsConpty.ts";

test("worker CRT flags stay scoped to Windows and keep caller flags", () => {
  const env = { CARGO_ENCODED_RUSTFLAGS: "-Clto=thin" };
  const args = ["build"];
  for (const target of [windowsX64, windowsArm]) {
    const native = workerBuild(target, args, env, ".", "win32");
    assert.deepEqual(native.args, args);
    assert.equal(native.env.CARGO_ENCODED_RUSTFLAGS, "-Clto=thin\x1f-Ctarget-feature=+crt-static");
    assert.equal(native.env.LIBGHOSTTY_VT_WINDOWS_LIBC, undefined);
  }
  assert.deepEqual(workerBuild("aarch64-apple-darwin", args, env, "."), { env, args });
  assert.equal(env.CARGO_ENCODED_RUSTFLAGS, "-Clto=thin");
});

test("both Windows workers use an explicitly prepared xwin SDK and a matching Zig libc file", (t) => {
  const root = mkdtempSync(join(tmpdir(), "misty-win-sdk-"));
  t.after(() => rmSync(root, { recursive: true, force: true }));
  const sdk = join(root, "xwin");
  const env = { XWIN_CACHE_DIR: root };
  const work = join(root, "workers");
  const build = (target: string) => workerBuild(target, ["build"], env, work, "darwin");
  assert.throws(() => build(windowsX64), /no installed/);
  mkdirSync(sdk);
  writeFileSync(join(sdk, "DONE"), "x86_64\n");
  assert.throws(() => build(windowsX64), /stdlib.h/);
  assert.throws(() => build(windowsArm), /no installed/);
  for (const leaf of [
    "sdk/include/ucrt/stdlib.h",
    "crt/include/vcruntime.h",
    "sdk/lib/ucrt/x86_64/ucrt.lib",
    "crt/lib/x86_64/vcruntime.lib",
    "sdk/lib/um/x86_64/kernel32.lib",
  ]) {
    mkdirSync(dirname(join(sdk, leaf)), { recursive: true });
    writeFileSync(join(sdk, leaf), "fixture");
  }
  for (const command of [cargoArgs]) {
    const { args, env: compiled } = workerBuild(
      windowsX64,
      command(windowsX64, true, true),
      env,
      work,
      "darwin",
    );
    assert.deepEqual(args.slice(0, 3), ["xwin", "build", "--locked"]);
    assert.equal(compiled.XWIN_ARCH, "x86_64");
    assert.equal(
      compiled.CARGO_TARGET_X86_64_PC_WINDOWS_MSVC_RUSTFLAGS,
      "-Ctarget-feature=+crt-static",
    );
    assert.equal(compiled.LIBGHOSTTY_VT_SIMD, "false");
    const lines = readFileSync(compiled.LIBGHOSTTY_VT_WINDOWS_LIBC!, "utf8").split("\n");
    assert.deepEqual(lines, [
      "include_dir=" + join(sdk, "sdk/include/ucrt"),
      "sys_include_dir=" + join(sdk, "crt/include"),
      "crt_dir=" + join(sdk, "sdk/lib/ucrt/x86_64"),
      "msvc_lib_dir=" + join(sdk, "crt/lib/x86_64"),
      "kernel32_lib_dir=" + join(sdk, "sdk/lib/um/x86_64"),
      "gcc_dir=",
      "",
    ]);
  }
});

const hash = (bytes: Buffer) => createHash("sha256").update(bytes).digest("hex");
const tauri = fileURLToPath(new URL("../desktop/src-tauri", import.meta.url));
const packaging = fileURLToPath(new URL("../packaging/desktop/windows", import.meta.url));
const metadata = () => JSON.parse(readFileSync(join(packaging, "conpty.json"), "utf8"));

test("resource digests match the login host and both pinned notice files", async (t) => {
  const manifest = metadata();
  const source = readFileSync(join(tauri, "crates/misty-core/src/protocol/conpty.rs"), "utf8");
  for (const file of manifest.bundles.x86_64.files) assert.ok(source.includes(file.sha256));
  for (const file of manifest.notices)
    assert.equal(hash(readFileSync(join(packaging, file.source))), file.sha256);
  const archive = join(mkdtempSync(join(tmpdir(), "misty-pin-")), "fake.nupkg");
  t.after(() => rmSync(dirname(archive), { recursive: true, force: true }));
  writeFileSync(archive, "wrong");
  const args = ["build", "--target", windowsX64];
  await assert.rejects(windowsResources(args, archive), /Wrong SHA-256/);
  await assert.rejects(windowsResources(["bundle", "-t", windowsX64], archive), /Wrong SHA-256/);
  assert.deepEqual((await windowsResources(args, "")).args, args);
  const arm = ["build", "--target", windowsArm];
  assert.deepEqual((await windowsResources(arm, archive)).args, arm);
});

test(
  "an isolated x64 package maps exactly the three ConPTY payloads, marker and notices",
  { skip: process.platform === "win32" },
  async (t) => {
    // The Windows packaging step also requires valid Microsoft signatures.
    const root = mkdtempSync(join(tmpdir(), "misty-win-archive-"));
    t.after(() => rmSync(root, { recursive: true, force: true }));
    const manifest = metadata();
    const { default: JSZip } = await import("jszip");
    const zip = new JSZip();
    for (const file of manifest.bundles.x86_64.files) {
      const bytes = Buffer.alloc(70);
      bytes.write("MZ");
      bytes.writeUInt32LE(64, 0x3c);
      bytes.write("PE", 64);
      bytes.writeUInt16LE(Number(file.pe_machine), 68);
      file.sha256 = hash(bytes);
      zip.file(file.source, bytes);
    }
    for (const file of manifest.notices) {
      mkdirSync(dirname(join(root, file.source)), { recursive: true });
      writeFileSync(join(root, file.source), readFileSync(join(packaging, file.source)));
    }
    zip.file("other.dll", "unexpected");
    const bytes = await zip.generateAsync({ type: "nodebuffer" });
    manifest.package.sha256 = hash(bytes);
    const archive = join(root, "local.nupkg");
    writeFileSync(archive, bytes);
    const metadataPath = join(root, "conpty.json");
    writeFileSync(metadataPath, JSON.stringify(manifest));
    const args = ["build", "-t", windowsX64, "--", "--extra"];
    const build = await windowsResources(args, archive, root, root);
    assert.equal(build.args[3], "--config");
    assert.deepEqual(build.args.slice(5), ["--", "--extra"]);
    const map: Record<string, string> = JSON.parse(build.args[4]).bundle.resources;
    assert.deepEqual(
      Object.values(map).sort(),
      [
        ...manifest.bundles.x86_64.files.map((f: { destination: string }) => f.destination),
        ...manifest.notices.map((f: { destination: string }) => f.destination),
        "conpty/misty-conpty.json",
      ].sort(),
    );
    assert.ok(Object.keys(map).every((path) => existsSync(path)));
    build.cleanup();
    assert.ok(Object.keys(map).every((path) => !existsSync(path)));
    manifest.bundles.x86_64.files[1].sha256 = "wrong";
    writeFileSync(metadataPath, JSON.stringify(manifest));
    await assert.rejects(windowsResources(args, archive, root, root), /Wrong SHA-256/);
  },
);

test(
  "a clean Windows dev build puts the worker beside the app before Tauri bundles",
  { skip: process.platform === "win32" },
  async (t) => {
    const { execFileSync } = await import("node:child_process");
    const { copyFileSync } = await import("node:fs");
    const root = mkdtempSync(join(tmpdir(), "misty-worker-build-"));
    t.after(() => rmSync(root, { recursive: true, force: true }));
    const tasks = join(root, "tasks");
    mkdirSync(tasks);
    for (const name of ["agentsProgram.ts", "windowsWorkers.ts"])
      copyFileSync(fileURLToPath(new URL(name, import.meta.url)), join(tasks, name));
    writeFileSync(join(tasks, "nahFetch.ts"), "");
    // No compiler, network, Tauri process or workspace outputs in this fixture.
    writeFileSync(
      join(root, "cargo"),
      "#!/usr/bin/env node\n" +
        [
          'const fs=require("node:fs"),path=require("node:path");',
          "const argv=process.argv.slice(2);",
          'if(!argv.includes("--locked")||!process.env.CARGO_TARGET_X86_64_PC_WINDOWS_MSVC_RUSTFLAGS?.includes("+crt-static"))process.exit(2);',
          'const target=argv[argv.indexOf("--target")+1],name=argv[argv.indexOf("--bin")+1];',
          'const release=argv.includes("--release");',
          'if(release && (process.env.CARGO_NET_OFFLINE!=="true" || process.env.RUSTUP_AUTO_INSTALL!=="0"))process.exit(3);',
          'const dest=path.join(process.env.CARGO_TARGET_DIR,target,release?"release":"debug");',
          "fs.mkdirSync(dest,{recursive:true});",
          'const pe=Buffer.alloc(70);pe.write("MZ");pe.writeUInt32LE(64,60);pe.write("PE",64);pe.writeUInt16LE(0x8664,68);',
          'fs.writeFileSync(path.join(dest,name+".exe"),Buffer.concat([pe,Buffer.from(name)]));',
        ].join("\n"),
      { mode: 0o755 },
    );
    const env = {
      PATH: root + ":" + dirname(process.execPath) + ":/usr/bin:/bin",
      CARGO_BUILD_TARGET: windowsX64,
      ZIG: "zig",
    };
    const run = () =>
      execFileSync(
        process.execPath,
        [
          "--input-type=module",
          "--eval",
          'import {buildAgentsProgram} from "./tasks/agentsProgram.ts"; buildAgentsProgram(["dev"]);',
        ],
        { cwd: root, env },
      );
    run();
    const target = join(root, "desktop/src-tauri", "target");
    execFileSync(process.execPath, [join(tasks, "agentsProgram.ts"), "build", "--offline"], {
      cwd: tmpdir(),
      env,
    });
    for (const program of ["misty-agents"]) {
      const built = readFileSync(join(target, windowsX64, "release", program + ".exe"));
      assert.equal(built.subarray(70).toString(), program);
      assert.deepEqual(
        built,
        readFileSync(join(target, "workers", program + "-" + windowsX64 + ".exe")),
      );
    }
    writeFileSync(join(target, windowsX64, "debug", "misty-agents.exe"), "stale");
    run();
    for (const program of ["misty-agents"]) {
      const sibling = readFileSync(join(target, windowsX64, "debug", program + ".exe"));
      assert.equal(sibling.subarray(70).toString(), program);
      assert.deepEqual(
        sibling,
        readFileSync(join(target, "workers", program + "-" + windowsX64 + ".exe")),
      );
    }
  },
);
