import { spawn } from "node:child_process";
import { randomUUID } from "node:crypto";
import { constants, copyFileSync, rmSync } from "node:fs";
import { basename, dirname, join, resolve } from "node:path";

export function prepareDevelopmentCopy(binary: string) {
  // Keep Cargo's output unlocked while the app runs. The worker resolver and
  // host peer check both require the desktop to sit beside its sidecars.
  const executable = join(dirname(binary), `misty-desktop-${process.pid}-${randomUUID()}.exe`);
  copyFileSync(binary, executable, constants.COPYFILE_EXCL);
  return executable;
}

if (process.argv[1] && basename(process.argv[1]) === "run_windows_desktop.ts") {
  try {
    const [executable, ...args] = process.argv.slice(2);
    if (process.platform !== "win32" || !executable) {
      throw new Error("The Windows development runner is launched by `npm run tauri dev`.");
    }
    const binary = resolve(executable);
    if (basename(binary) !== "misty-desktop.exe") {
      throw new Error("The Misty development runner only runs misty-desktop.exe.");
    }
    const copy = prepareDevelopmentCopy(binary);
    process.once("exit", () => {
      try {
        rmSync(copy, { force: true });
      } catch {
        // Windows may still hold a handle if the runner was interrupted.
      }
    });
    const child = spawn(copy, args, { stdio: "inherit" });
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
