// Never install tools or acquire a Windows SDK.
import { closeSync, openSync, readFileSync, readSync, statSync } from "node:fs";
import { join, resolve } from "node:path";

export const windowsX64 = "x86_64-pc-windows-msvc";
export const windowsArm = "aarch64-pc-windows-msvc";

export function checkWindowsImage(path: string, target: string) {
  const machine = target === windowsX64 ? 0x8664 : target === windowsArm ? 0xaa64 : undefined;
  if (machine === undefined) throw new Error("Unsupported Windows target " + target);
  const fd = openSync(path, "r");
  try {
    const header = Buffer.alloc(64);
    const image = Buffer.alloc(6);
    if (
      readSync(fd, header, 0, 64, 0) !== 64 ||
      header.readUInt16LE(0) !== 0x5a4d ||
      readSync(fd, image, 0, 6, header.readUInt32LE(0x3c)) !== 6 ||
      image.readUInt32LE(0) !== 0x4550 ||
      image.readUInt16LE(4) !== machine
    )
      throw new Error(path + " must be a PE image for " + target);
  } finally {
    closeSync(fd);
  }
}

export function workerBuild(
  target: string,
  args: string[],
  env: NodeJS.ProcessEnv,
  platform = process.platform,
) {
  if (target !== windowsX64 && target !== windowsArm) return { args, env };
  const flags =
    env.CARGO_ENCODED_RUSTFLAGS !== undefined
      ? "CARGO_ENCODED_RUSTFLAGS"
      : env.RUSTFLAGS !== undefined
        ? "RUSTFLAGS"
        : "CARGO_TARGET_" + target.replaceAll("-", "_").toUpperCase() + "_RUSTFLAGS";
  const separator = flags === "CARGO_ENCODED_RUSTFLAGS" ? "\x1f" : " ";
  const build: NodeJS.ProcessEnv = {
    ...env,
    [flags]: [env[flags], "-Ctarget-feature=+crt-static"].filter(Boolean).join(separator),
  };
  if (platform === "win32") return { args, env: build };

  // Only opt in with an explicitly populated cache. cargo-xwin otherwise
  // tries to download a kit when its DONE marker is absent or incomplete.
  if (env.XWIN_CACHE_DIR) {
    const arch = target.split("-")[0];
    const root = resolve(env.XWIN_CACHE_DIR, "xwin");
    const installed = join(root, "DONE");
    if (
      !statSync(installed, { throwIfNoEntry: false })?.isFile() ||
      !readFileSync(installed, "utf8").split("\n")[0].split(/\s+/).includes(arch)
    ) {
      throw new Error("The configured cargo-xwin cache has no installed " + arch + " Windows SDK.");
    }
    build.XWIN_CROSS_COMPILER = "clang-cl";
    build.XWIN_ARCH = arch;
    args = ["xwin", ...args];
  }
  return { args, env: build };
}
