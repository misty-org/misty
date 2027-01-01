import { execFileSync, spawnSync } from "node:child_process";
import {
  closeSync,
  constants,
  copyFileSync,
  existsSync,
  lstatSync,
  mkdirSync,
  mkdtempSync,
  openSync,
  readFileSync,
  readSync,
  renameSync,
  rmSync,
} from "node:fs";
import { basename, dirname, join } from "node:path";
import { fileURLToPath } from "node:url";
import { workerBuild, checkWindowsImage } from "./windowsWorkers.ts";

const tauri = fileURLToPath(new URL("../desktop/src-tauri", import.meta.url));
const nahFetch = fileURLToPath(new URL("./nahFetch.ts", import.meta.url));

function targetOf(args: string[]): string | undefined {
  for (const [index, arg] of args.entries()) {
    if (arg === "--") break;
    if (arg === "--target" || arg === "-t") return args[index + 1];
    if (arg.startsWith("--target=")) return arg.slice("--target=".length);
  }
  return undefined;
}

function host(): string {
  const described = execFileSync("rustc", ["-vV"], { encoding: "utf8" });
  const line = described.split("\n").find((entry) => entry.startsWith("host: "));
  if (!line) throw new Error("rustc didn't say which computer it builds for.");
  return line.slice("host: ".length).trim();
}

export function agentsBuilds(args: string[]): {
  release: boolean;
  targets: string[];
  bundle: string;
} {
  const options = args.slice(1, args.includes("--") ? args.indexOf("--") : undefined);
  const release =
    (args[0] === "build" || args[0] === "bundle") &&
    !options.includes("--debug") &&
    !options.includes("-d");
  const asked = targetOf(args) ?? process.env.CARGO_BUILD_TARGET ?? host();
  const targets =
    asked === "universal-apple-darwin" ? ["aarch64-apple-darwin", "x86_64-apple-darwin"] : [asked];
  return { release, targets, bundle: asked };
}

export function cargoArgs(
  target: string,
  release: boolean,
  explicitTarget: boolean,
  includeCefHelper = false,
): string[] {
  const cargo = [
    "build",
    "--locked",
    "--manifest-path",
    join(tauri, "Cargo.toml"),
    "-p",
    "misty-agents",
    "--bin",
    "misty-agents",
  ];
  if (includeCefHelper) cargo.push("-p", "misty-cef", "--bin", "misty-cef-helper");
  if (release) cargo.push("--release");
  if (explicitTarget) cargo.push("--target", target);
  return cargo;
}

export function zigFor(
  env: NodeJS.ProcessEnv,
  brewPrefix: () => string | undefined,
): string | undefined {
  if (env.ZIG) return env.ZIG;
  const prefix = brewPrefix();
  if (!prefix) return undefined;
  const zig = join(prefix, "bin", "zig");
  return existsSync(zig) ? zig : undefined;
}

function brewZigPrefix(): string | undefined {
  try {
    return execFileSync("brew", ["--prefix", "zig@0.16"], {
      encoding: "utf8",
      stdio: ["ignore", "pipe", "ignore"],
    }).trim();
  } catch {
    return undefined;
  }
}

const programs = ["misty-agents"] as const;
type Program = (typeof programs)[number];
type Outputs = Record<Program, readonly string[]>;

// Validate the build before replacing the staged worker.
export function stageDesktopPrograms(
  workers: string,
  bundle: string,
  outputs: Outputs,
  replace: (source: string, destination: string) => void = renameSync,
) {
  publishPrograms(workers, bundle, outputs, false, replace);
}

// Tauri copies externalBin during its build, but a dev reload can reuse the
// last Cargo build. Keep the host in the same directory for authenticated
// handoff. Never search PATH for a worker.
export function installDevelopmentPrograms(
  binary: string,
  workers = join(tauri, "target", "workers"),
) {
  if (process.platform !== "darwin" || basename(binary) !== "misty-desktop")
    throw new Error("Expected the Misty macOS development executable.");
  if (!lstatSync(binary).isFile() || !lstatSync(workers).isDirectory())
    throw new Error("Expected a local desktop build and a staged worker directory.");
  const slices = execFileSync("/usr/bin/lipo", ["-archs", binary], { encoding: "utf8" })
    .trim()
    .split(/\s+/)
    .sort()
    .join(" ");
  const bundle = new Map([
    ["arm64", "aarch64-apple-darwin"],
    ["x86_64", "x86_64-apple-darwin"],
    ["arm64 x86_64", "universal-apple-darwin"],
  ]).get(slices);
  if (!bundle) throw new Error(`Unsupported macOS desktop architecture: ${slices}.`);
  publishPrograms(
    dirname(binary),
    bundle,
    {
      "misty-agents": [join(workers, `misty-agents-${bundle}`)],
    },
    true,
  );
}

// Ghostty supports little-endian 64-bit Linux on these two architectures.
// Accept ordinary ELF executables and position-independent executables (ET_DYN).
function checkLinuxImage(path: string, target: string) {
  const arch = /^(x86_64|aarch64)-unknown-linux-(gnu|musl)$/.exec(target)?.[1];
  const machine = arch === "x86_64" ? 62 : arch === "aarch64" ? 183 : undefined;
  const fd = openSync(path, "r");
  try {
    const header = Buffer.alloc(64);
    if (
      readSync(fd, header, 0, 64, 0) !== 64 ||
      header.readUInt32BE(0) !== 0x7f454c46 ||
      header[4] !== 2 ||
      header[5] !== 1 ||
      header[6] !== 1 ||
      ![2, 3].includes(header.readUInt16LE(16)) ||
      header.readUInt16LE(18) !== machine ||
      header.readBigUInt64LE(24) === 0n
    )
      throw new Error(path + " must be a 64-bit ELF executable for " + target);
  } finally {
    closeSync(fd);
  }
}

// Validate both inputs before publication. A Windows process can hold the
// second destination open even after validation. Keep the previous bytes
// available for rollback, without renaming either live file out of the way.
function revision(path: string) {
  const file = lstatSync(path, { throwIfNoEntry: false, bigint: true });
  if (!file) return;
  if (!file.isFile()) throw new Error("Invalid worker at " + path);
  return [file.dev, file.ino, file.mode, file.mtimeNs, file.size].join(":");
}

function publishPrograms(
  workers: string,
  bundle: string,
  outputs: Outputs,
  development: boolean,
  replace: (source: string, destination: string) => void = renameSync,
) {
  const suffix = bundle.includes("windows") ? ".exe" : "";
  const mac = bundle.endsWith("-apple-darwin");
  const linux = bundle.includes("-unknown-linux-");
  const universal = bundle === "universal-apple-darwin";
  const combine = universal && !development;
  const architectures = universal
    ? ["arm64", "x86_64"]
    : [bundle.split("-")[0] === "aarch64" ? "arm64" : "x86_64"];
  mkdirSync(workers, { recursive: true });
  if (!lstatSync(workers).isDirectory()) throw new Error("Invalid desktop worker directory.");
  const staging = mkdtempSync(join(workers, ".staging-"));
  let retain = false;
  try {
    const files = programs.map((program) => {
      const built = outputs[program];
      if (built.length !== (combine ? 2 : 1))
        throw new Error(`Missing ${program} build for ${bundle}.`);
      for (const source of built) {
        const file = lstatSync(source);
        if (!file.isFile() || !file.size || ((mac || linux) && !(file.mode & 0o111)))
          throw new Error(`${program} is missing or invalid for ${bundle}.`);
      }
      const name = development ? program + suffix : `${program}-${bundle}${suffix}`;
      const destination = join(workers, name);
      const current = lstatSync(destination, { throwIfNoEntry: false });
      if (current && !current.isFile()) throw new Error(`Invalid worker at ${destination}.`);
      if (development && built[0] === destination) return;
      const staged = join(staging, name);
      if (combine)
        execFileSync("lipo", ["-create", "-output", staged, ...built], { stdio: "inherit" });
      else copyFileSync(built[0], staged, constants.COPYFILE_FICLONE);
      if (mac && process.platform === "darwin") {
        try {
          execFileSync("/usr/bin/lipo", [staged, "-verify_arch", ...architectures], {
            stdio: "pipe",
          });
        } catch {
          throw new Error(`${program} must include ${architectures.join(" and ")} for ${bundle}.`);
        }
      }
      if (suffix) checkWindowsImage(staged, bundle);
      if (linux) checkLinuxImage(staged, bundle);
      // Avoid replacing a current output (or a live host's inode) when the
      // bytes are unchanged; rewriting target/workers/misty-agents-* bumps its
      // mtime and forces tauri-build to recompile and relink misty-desktop.
      if (
        current &&
        current.size === lstatSync(staged).size &&
        (suffix
          ? readFileSync(destination).equals(readFileSync(staged))
          : (current.mode & 0o111) !== 0 &&
            spawnSync("/usr/bin/cmp", ["-s", destination, staged]).status === 0)
      )
        return;
      const before = revision(destination);
      const backup = join(staging, name + ".previous");
      if (before)
        copyFileSync(destination, backup, constants.COPYFILE_FICLONE | constants.COPYFILE_EXCL);
      return { staged, destination, before, backup, after: revision(staged) };
    });
    const committed: NonNullable<(typeof files)[number]>[] = [];
    try {
      for (const file of files) {
        if (!file) continue;
        if (revision(file.destination) !== file.before)
          throw new Error("Worker changed while staging " + file.destination);
        replace(file.staged, file.destination);
        committed.push(file);
      }
      for (const file of committed) {
        if (revision(file.destination) !== file.after)
          throw new Error("Worker changed while publishing " + file.destination);
      }
    } catch (error) {
      const failures: unknown[] = [];
      for (const file of committed.reverse()) {
        try {
          // A concurrent producer may have published its own version.
          // Never overwrite or delete a worker this invocation did not write.
          if (revision(file.destination) !== file.after)
            throw new Error("Worker changed during rollback at " + file.destination);
          if (file.before) renameSync(file.backup, file.destination);
          else rmSync(file.destination);
        } catch (rollback) {
          failures.push(rollback);
        }
      }
      if (failures.length) {
        retain = true;
        throw new AggregateError(
          [error, ...failures],
          "Desktop worker rollback incomplete. Recovery files remain at " + staging,
        );
      }
      throw error;
    }
  } finally {
    if (!retain) rmSync(staging, { recursive: true, force: true });
  }
}

export function buildAgentsProgram(
  args: string[],
  standalone = false,
  options?: { includeCefHelper?: boolean },
) {
  if (args[0] !== "dev" && args[0] !== "build") return;
  if (args.includes("--help") || args.includes("-h")) return;
  const build = agentsBuilds(args);
  const { release, targets, bundle } = build;
  const zig = zigFor(process.env, brewZigPrefix);
  const env = zig ? { ...process.env, ZIG: zig } : process.env;
  const explicitTarget = Boolean(targetOf(args) || process.env.CARGO_BUILD_TARGET);
  const includeCefHelper = Boolean(options?.includeCefHelper);
  const suffix = bundle.includes("windows") ? ".exe" : "";
  const workers = join(tauri, "target", "workers");
  const outputs: Outputs = { "misty-agents": [] };
  for (const [program, root, command] of [
    ["misty-agents", tauri, cargoArgs],
  ] as const) {
    // Share the workspace's single `target/` directory so `misty-agents`, `misty-cef-helper`,
    // and `misty-desktop` reuse compiled dependencies instead of building everything twice.
    const targetDir = join(root, "target");
    const built = targets.map((target) => {
      // misty-agents carries the guard's own program.
      execFileSync(process.execPath, [nahFetch, target], { stdio: "inherit" });
      const build = workerBuild(
        target,
        command(target, release, explicitTarget, includeCefHelper),
        env,
        workers,
      );
      execFileSync("cargo", build.args, {
        stdio: "inherit",
        env: { ...build.env, CARGO_TARGET_DIR: targetDir },
      });
      return join(
        targetDir,
        ...(explicitTarget ? [target] : []),
        release ? "release" : "debug",
        program + suffix,
      );
    });
    outputs[program] = built;
  }
  stageDesktopPrograms(workers, bundle, outputs);
  // A worker-only dev build has no Tauri bundling step. Install each CPU's
  // worker beside its matching Cargo host so the host and its isolated tests
  // resolve the same executable even before the first desktop launch.
  if (args[0] === "dev" || standalone) {
    targets.forEach((target, index) => {
      if (
        !target.endsWith("-windows-msvc") &&
        !target.includes("-unknown-linux-") &&
        !(process.platform === "darwin" && target.endsWith("-apple-darwin"))
      )
        return;
      const host = outputs["misty-agents"][index];
      const desktopDir = join(
        tauri,
        "target",
        ...(explicitTarget ? [target] : []),
        release ? "release" : "debug",
      );
      publishPrograms(
        desktopDir,
        target,
        { "misty-agents": [host] },
        true,
      );
    });
  }
  return build;
}

// A source-only export has no Tauri CLI, Node dependencies or frontend.
// Keep the worker on the same build path as the desktop and never start it.
export function workerCommand(args: string[], envTarget?: string) {
  const [mode, ...options] = args;
  if (mode !== "dev" && mode !== "build")
    throw new Error("Usage: node tasks/agents_program.ts dev|build [--target TRIPLE] [--offline]");
  let target: string | undefined;
  let offline = false;
  for (let i = 0; i < options.length; i++) {
    const arg = options[i];
    if (arg === "--offline") offline = true;
    else if (target === undefined && (arg === "--target" || arg.startsWith("--target="))) {
      target = arg === "--target" ? options[++i] : arg.slice("--target=".length);
      if (!target) throw new Error("Missing desktop worker target");
    } else throw new Error("Unknown desktop worker argument " + arg);
  }
  target ??= envTarget;
  if (
    target !== undefined &&
    !/^(?:universal-apple-darwin|(?:aarch64|x86_64)-(?:apple-darwin|pc-windows-msvc|unknown-linux-(?:gnu|musl)))$/.test(
      target,
    )
  )
    throw new Error("Unsupported desktop worker target " + target);
  return { args: target ? [mode, "--target", target] : [mode], offline };
}

if (import.meta.main) {
  try {
    const { args, offline } = workerCommand(process.argv.slice(2), process.env.CARGO_BUILD_TARGET);
    process.chdir(dirname(tauri));
    if (offline) {
      process.env.RUSTUP_AUTO_INSTALL = "0";
      process.env.CARGO_NET_OFFLINE = "true";
    }
    buildAgentsProgram(args, true);
  } catch (error) {
    console.error(error instanceof Error ? error.message : error);
    process.exitCode = 1;
  }
}
