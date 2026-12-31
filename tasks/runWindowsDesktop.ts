import { spawn } from "node:child_process";
import { randomUUID } from "node:crypto";
import { constants, copyFileSync, existsSync, rmSync } from "node:fs";
import { homedir } from "node:os";
import { basename, dirname, join, resolve } from "node:path";
import {
  buildWindowsDesktopDll,
  prepareSandboxedDevCopy,
  pruneStaleWindowsDevCopies,
} from "./windowsCef.ts";

export function prepareDevelopmentCopy(binary: string): string {
  // Keep Cargo's output unlocked while the app runs. The worker resolver and
  // host peer check both require the desktop to sit beside its sidecars.
  const executable = join(dirname(binary), `misty-desktop-${process.pid}-${randomUUID()}.exe`);
  copyFileSync(binary, executable, constants.COPYFILE_EXCL);
  return executable;
}

export function prepareDevelopmentLaunch(binary: string) {
  const dir = dirname(binary);
  pruneStaleWindowsDevCopies(dir);
  const cefDir = process.env.CEF_PATH || join(homedir(), ".local", "share", "cef");
  if (existsSync(join(cefDir, "bootstrap.exe"))) {
    const parent = dirname(dir);
    const parentName = basename(parent);
    const explicitTarget = parentName !== "target" && parentName.endsWith("-pc-windows-msvc");
    const tauriDir = explicitTarget ? dirname(dirname(parent)) : dirname(parent);
    if (existsSync(join(tauriDir, "Cargo.toml"))) {
      const target = explicitTarget
        ? parentName
        : process.arch === "arm64"
          ? "aarch64-pc-windows-msvc"
          : "x86_64-pc-windows-msvc";
      buildWindowsDesktopDll(tauriDir, target, basename(dir) === "release", explicitTarget);
    }
  }
  const dllPath = join(dir, "misty_lib.dll");
  if (existsSync(dllPath) && existsSync(join(cefDir, "bootstrap.exe"))) {
    return prepareSandboxedDevCopy(binary, cefDir, `${process.pid}-${randomUUID()}`);
  }
  const executable = prepareDevelopmentCopy(binary);
  return {
    executable,
    dll: "",
    cleanup: () => {
      try {
        rmSync(executable, { force: true });
      } catch {
        // Windows may still hold a handle if the runner was interrupted.
      }
    },
  };
}

if (process.argv[1] && basename(process.argv[1]) === "runWindowsDesktop.ts") {
  try {
    const [executable, ...args] = process.argv.slice(2);
    if (process.platform !== "win32" || !executable) {
      throw new Error("The Windows development runner is launched by `npm run tauri dev`.");
    }
    const binary = resolve(executable);
    if (basename(binary) !== "misty-desktop.exe") {
      throw new Error("The Misty development runner only runs misty-desktop.exe.");
    }
    const copy = prepareDevelopmentLaunch(binary);
    process.once("exit", copy.cleanup);
    const child = spawn(copy.executable, args, { stdio: "inherit" });
    const stop = () => {
      if (child.pid)
        spawn("taskkill", ["/pid", String(child.pid), "/t", "/f"], { stdio: "ignore" });
    };
    process.on("SIGINT", stop);
    process.on("SIGTERM", stop);
    process.on("exit", stop);
    child.on("exit", (code) => {
      process.removeListener("exit", stop);
      process.exit(code ?? 1);
    });
    child.on("error", (error) => {
      console.error(error.message);
      process.exit(1);
    });
  } catch (error) {
    console.error(error instanceof Error ? error.message : error);
    process.exitCode = 1;
  }
}
