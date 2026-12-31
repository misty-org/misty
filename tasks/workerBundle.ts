// Tauri runs the hook for both build and bundle. A bare bundle command
// bypasses the usual launcher and may see empty cargo-check placeholders.
import { createHash } from "node:crypto";
import { existsSync, lstatSync, readFileSync } from "node:fs";
import { homedir } from "node:os";
import { join } from "node:path";
import { fileURLToPath } from "node:url";
import { buildAgentsProgram, workerCommand } from "./agentsProgram.ts";
import { buildWindowsDesktopDll, stageWindowsCefRuntime } from "./windowsCef.ts";

const workers = fileURLToPath(new URL("../desktop/src-tauri/target/workers/", import.meta.url));

// This receipt lives only for this CLI invocation. A previous development
// build, a different CPU, or one replaced worker must never satisfy it.
export function workerDigest(target: string, release: boolean, folder = workers) {
  const hash = createHash("sha256").update(JSON.stringify([target, release]));
  const windows = target.endsWith("-pc-windows-msvc");
  if (!lstatSync(folder).isDirectory()) throw new Error("Invalid desktop worker folder.");
  for (const name of ["misty-agents"]) {
    const file = join(folder, name + "-" + target + (windows ? ".exe" : ""));
    const entry = lstatSync(file);
    if (!entry.isFile() || !entry.size || (!windows && !(entry.mode & 0o111)))
      throw new Error("Invalid desktop worker " + name + " for " + target);
    hash.update(createHash("sha256").update(readFileSync(file)).digest());
  }
  return hash.digest("hex");
}

export function prepareDesktopWorkers(
  args: string[],
  options?: { includeCefHelper?: boolean },
) {
  delete process.env.MISTY_BUILD_WORKERS_SHA256;
  const result = buildAgentsProgram(args, false, options);
  if (result && args[0] === "build")
    process.env.MISTY_BUILD_WORKERS_SHA256 = workerDigest(result.bundle, result.release);
}

export function beforeBundle(env: NodeJS.ProcessEnv, folder = workers, build = buildAgentsProgram) {
  const target = env.TAURI_ENV_TARGET_TRIPLE;
  if (env.TAURI_ENV_PLATFORM === "ios" || env.TAURI_ENV_PLATFORM === "android") return;
  if (!target) throw new Error("Missing Tauri desktop bundle target.");
  const { args } = workerCommand(["build", "--target", target]);
  const release = env.TAURI_ENV_DEBUG !== "true";
  const expected = env.MISTY_BUILD_WORKERS_SHA256;
  if (!expected) {
    // Direct Tauri and standalone bundle commands have no in-process
    // receipt. Rebuild both binaries with Cargo's locked dependency graph.
    if (!release) args.push("--debug");
    build(args);
  }
  const actual = workerDigest(target, release, folder);
  if (expected && expected !== actual)
    throw new Error("Desktop workers changed during the build. Rebuild the matching pair.");
  if (target.endsWith("-pc-windows-msvc")) {
    const tauriTarget = join(folder, "..");
    const tauriDir = join(tauriTarget, "..");
    const profileDir = release ? "release" : "debug";
    const cefDir = env.CEF_PATH || join(homedir(), ".local", "share", "cef");
    if (existsSync(join(cefDir, "bootstrap.exe"))) {
      if (existsSync(join(tauriDir, "Cargo.toml"))) {
        const explicitTarget = existsSync(join(tauriTarget, target, profileDir));
        buildWindowsDesktopDll(tauriDir, target, release, explicitTarget);
      }
      const dllCandidates = [
        join(tauriTarget, target, profileDir, "misty_lib.dll"),
        join(tauriTarget, profileDir, "misty_lib.dll"),
      ];
      const dllPath = dllCandidates.find((candidate) => existsSync(candidate));
      if (dllPath) {
        stageWindowsCefRuntime({
          cefDir,
          dllPath,
          targetDir: join(tauriTarget, "windows-cef-stage"),
          exeName: "misty-desktop-bootstrap.exe",
          dllName: "misty-desktop.dll",
        });
      }
    }
  }
}

if (import.meta.main) {
  try {
    beforeBundle(process.env);
  } catch (error) {
    console.error(error instanceof Error ? error.message : error);
    process.exitCode = 1;
  }
}
