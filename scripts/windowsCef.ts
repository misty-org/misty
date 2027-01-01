// Stages Misty's sandboxed Windows CEF bootstrap wrapper:
// CEF's prebuilt `bootstrap.exe` (which links Chromium's Windows sandbox broker) is staged as
// `<exeName>` beside `<exeStem>.dll` (copied from Cargo's `misty_lib.dll`, which exports
// `RunWinMain`) together with all required CEF runtime DLLs, shaders, ICU data, and locales.

import { execFileSync } from "node:child_process";
import {
  constants,
  copyFileSync,
  cpSync,
  existsSync,
  mkdirSync,
  readdirSync,
  rmSync,
} from "node:fs";
import { basename, dirname, join } from "node:path";

const CEF_WINDOWS_RUNTIME_FILES = [
  "libcef.dll",
  "chrome_elf.dll",
  "libEGL.dll",
  "libGLESv2.dll",
  "d3dcompiler_47.dll",
  "dxil.dll",
  "dxcompiler.dll",
  "vk_swiftshader.dll",
  "vk_swiftshader_icd.json",
  "vulkan-1.dll",
  "v8_context_snapshot.bin",
  "snapshot_blob.bin",
  "icudtl.dat",
  "chrome_100_percent.pak",
  "chrome_200_percent.pak",
  "resources.pak",
];

export interface StageWindowsCefOptions {
  /** Directory containing extracted CEF Windows binaries (`bootstrap.exe`, `libcef.dll`, etc.). */
  cefDir: string;
  /** Path to Cargo's compiled `misty_lib.dll` (`cdylib` exporting `RunWinMain`). */
  dllPath: string;
  /** Destination directory where `misty-desktop.exe`, `misty-desktop.dll`, and CEF assets land. */
  targetDir: string;
  /** Staged GUI executable name (default `misty-desktop.exe`). */
  exeName?: string;
  /** Optional paired DLL name (default `<exeStem>.dll`). */
  dllName?: string;
  /** Optional console executable name for `bootstrapc.exe` (default `misty-desktop-console.exe`). */
  consoleExeName?: string;
  /** When true, fail if `exeName` or its paired DLL already exists (used for unique dev copies). */
  exclusive?: boolean;
}

export interface StagedWindowsCefResult {
  executable: string;
  dll: string;
  consoleExecutable?: string;
  copiedRuntimeFiles: string[];
}

function resolveCefFile(cefDir: string, name: string): string | null {
  for (const candidate of [join(cefDir, name), join(cefDir, "Release", name), join(cefDir, "Resources", name)]) {
    if (existsSync(candidate)) return candidate;
  }
  return null;
}

/**
 * Stages CEF's prebuilt `bootstrap.exe` + Misty's `misty_lib.dll` (renamed to match the exe stem)
 * + CEF runtime DLLs/resources/locales into `targetDir`.
 */
export function stageWindowsCefRuntime(options: StageWindowsCefOptions): StagedWindowsCefResult {
  const exeName = options.exeName ?? "misty-desktop.exe";
  if (!exeName.toLowerCase().endsWith(".exe")) {
    throw new Error(`Windows executable name must end in .exe: ${exeName}`);
  }
  const stem = exeName.slice(0, -4);
  const bootstrapSrc = resolveCefFile(options.cefDir, "bootstrap.exe");
  if (!bootstrapSrc) {
    throw new Error(
      `CEF Windows sandbox host bootstrap.exe not found in ${options.cefDir}. Run \`node tasks/cef_fetch.ts --platform windows64\` first.`,
    );
  }
  if (!existsSync(options.dllPath)) {
    throw new Error(
      `Misty cdylib not found at ${options.dllPath}. Build misty_lib before staging the Windows CEF sandbox wrapper.`,
    );
  }

  mkdirSync(options.targetDir, { recursive: true });
  const mode = options.exclusive ? constants.COPYFILE_EXCL : 0;
  const executable = join(options.targetDir, exeName);
  const dll = join(options.targetDir, options.dllName ?? `${stem}.dll`);
  copyFileSync(bootstrapSrc, executable, mode);
  copyFileSync(options.dllPath, dll, mode);

  let consoleExecutable: string | undefined;
  const bootstrapcSrc = resolveCefFile(options.cefDir, "bootstrapc.exe");
  if (bootstrapcSrc && options.consoleExeName) {
    consoleExecutable = join(options.targetDir, options.consoleExeName);
    copyFileSync(bootstrapcSrc, consoleExecutable, mode);
  }

  const copiedRuntimeFiles: string[] = [];
  for (const name of CEF_WINDOWS_RUNTIME_FILES) {
    const src = resolveCefFile(options.cefDir, name);
    if (!src) continue;
    const dst = join(options.targetDir, name);
    if (!options.exclusive || !existsSync(dst)) {
      copyFileSync(src, dst);
    }
    copiedRuntimeFiles.push(name);
  }

  const localesSrc = resolveCefFile(options.cefDir, "locales");
  if (localesSrc) {
    const localesDst = join(options.targetDir, "locales");
    if (!options.exclusive || !existsSync(localesDst)) {
      cpSync(localesSrc, localesDst, { recursive: true, force: true });
    }
    copiedRuntimeFiles.push("locales");
  }

  return { executable, dll, consoleExecutable, copiedRuntimeFiles };
}

/**
 * Stages a unique sandboxed dev launcher pair (`misty-desktop-<pid>-<id>.exe` + `.dll`)
 * beside Cargo's build directory so `cargo build` can overwrite `misty_lib.dll` freely while
 * Misty runs inside Chromium's Windows sandbox.
 */
export function prepareSandboxedDevCopy(
  cargoBinary: string,
  cefDir: string,
  uniqueSuffix: string,
): { executable: string; dll: string; cleanup: () => void } {
  const dir = dirname(cargoBinary);
  const dllPath = join(dir, "misty_lib.dll");
  const exeName = `misty-desktop-${uniqueSuffix}.exe`;
  const staged = stageWindowsCefRuntime({
    cefDir,
    dllPath,
    targetDir: dir,
    exeName,
    exclusive: true,
  });
  return {
    executable: staged.executable,
    dll: staged.dll,
    cleanup: () => {
      for (const file of [staged.executable, staged.dll]) {
        try {
          rmSync(file, { force: true });
        } catch {
          // Windows may briefly retain the image handle right after termination.
        }
      }
    },
  };
}

/**
 * Removes stale `misty-desktop-*.exe` / `.dll` dev launcher copies left behind by crashed runs.
 */
export function pruneStaleWindowsDevCopies(dir: string): void {
  if (!existsSync(dir)) return;
  for (const entry of readdirSync(dir)) {
    if (/^misty-desktop-\d+-[0-9a-f-]+\.(?:exe|dll)$/i.test(entry)) {
      try {
        rmSync(join(dir, entry), { force: true });
      } catch {
        // Ignore locked active copies.
      }
    }
  }
}

export function pairedDllName(exePath: string): string {
  const name = basename(exePath);
  return name.toLowerCase().endsWith(".exe") ? `${name.slice(0, -4)}.dll` : `${name}.dll`;
}

/**
 * Builds `misty_lib.dll` (`cdylib` exporting `RunWinMain`) on demand for Windows CEF sandboxing,
 * keeping `cdylib` out of `Cargo.toml` so macOS and Linux builds never link or leak unhashed dylibs.
 */
export function buildWindowsDesktopDll(
  tauriDir: string,
  target: string,
  release: boolean,
  explicitTarget: boolean,
): void {
  const args = [
    "rustc",
    "--locked",
    "--manifest-path",
    join(tauriDir, "Cargo.toml"),
    "-p",
    "misty-desktop",
    "--lib",
    "--crate-type",
    "cdylib",
    ...(release ? ["--release"] : []),
    ...(explicitTarget ? ["--target", target] : []),
  ];
  const env: NodeJS.ProcessEnv = { ...process.env, CARGO_TARGET_DIR: join(tauriDir, "target") };
  for (const name of Object.keys(env)) {
    if (/^(CARGO_(PKG|MANIFEST)_|TAURI_|OUT_DIR$)/.test(name)) delete env[name];
  }
  execFileSync("cargo", args, { stdio: "inherit", env });
}
