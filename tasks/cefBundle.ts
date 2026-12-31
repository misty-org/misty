// Bundles proprietary-codec CEF runtime assets and helper bundles into `npm run tauri -- build`
// and `bundle` across macOS, Linux, and Windows via Tauri's `--config` injection, matching
// `tasks/botComputer.ts`. Needed because `tauri-runtime-cef` is folded into `misty-cef`, so
// `@tauri-apps/cli` does not auto-detect CEF from Cargo metadata.

import { execFileSync } from "node:child_process";
import {
  chmodSync,
  constants,
  copyFileSync,
  cpSync,
  existsSync,
  mkdirSync,
  readdirSync,
  readFileSync,
  rmSync,
  writeFileSync,
} from "node:fs";
import { join, relative, resolve } from "node:path";
import { fileURLToPath } from "node:url";
import { agentsBuilds } from "./agentsProgram.ts";
import { defaultCefDir, resolveCefPlatform } from "./cefFetch.ts";
import { buildCefHelperForBundle, CEF_HELPER_NAMES } from "./cefHelper.ts";

const desktop = fileURLToPath(new URL("../desktop/src-tauri", import.meta.url));
const helperEntitlements = join(desktop, "packaging", "Entitlements.helper.plist");

const LINUX_CEF_RUNTIME_FILES = [
  "libcef.so",
  "libEGL.so",
  "libGLESv2.so",
  "libvk_swiftshader.so",
  "vk_swiftshader_icd.json",
  "libvulkan.so.1",
  "icudtl.dat",
  "v8_context_snapshot.bin",
  "snapshot_blob.bin",
  "chrome_100_percent.pak",
  "chrome_200_percent.pak",
  "resources.pak",
  "chrome-sandbox",
];

const WINDOWS_CEF_RUNTIME_FILES = [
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

/**
 * The languages Chromium's own words ship in. Misty is in English and always asks Chromium for English, so the rest
 * only keep its menus and dialogs readable where the system picks the language itself. Its other languages are 40 MB.
 */
const CEF_LANGUAGES = [
  "en",
  "en_US",
  "en_GB",
  "es",
  "es_419",
  "fr",
  "de",
  "it",
  "pt_BR",
  "ja",
  "ko",
  "zh_CN",
  "zh_TW",
];

/** Whether a language file ships: `pt_BR.lproj` or `pt_BR_FEMININE.lproj` on a Mac, `pt-BR.pak` elsewhere. */
export function shipsLanguage(entry: string): boolean {
  const language = entry
    .replace(/\.(lproj|pak(\.info)?)$/, "")
    .replaceAll("-", "_")
    .replace(/_(FEMININE|MASCULINE|NEUTER)$/, "");
  return CEF_LANGUAGES.includes(language);
}

/**
 * Chromium's software graphics, which a Mac never needs: every Mac has a graphics chip. Linux and Windows keep them for
 * virtual machines and missing drivers.
 */
const MAC_UNUSED_LIBRARIES = ["libvk_swiftshader.dylib", "vk_swiftshader_icd.json"];

/** A copy of Chromium's framework with only what a Mac uses. It shares its blocks with the original on APFS. */
export function stageMacFramework(framework: string, folder: string): string {
  const staged = join(folder, "Chromium Embedded Framework.framework");
  rmSync(staged, { recursive: true, force: true });
  mkdirSync(folder, { recursive: true });
  cpSync(framework, staged, {
    recursive: true,
    verbatimSymlinks: true,
    mode: constants.COPYFILE_FICLONE,
  });
  const resources = join(staged, "Resources");
  for (const entry of readdirSync(resources)) {
    if (entry.endsWith(".lproj") && !shipsLanguage(entry))
      rmSync(join(resources, entry), { recursive: true });
  }
  if (!existsSync(join(resources, "en.lproj")))
    throw new Error(`Chromium's English words are missing from ${framework}.`);
  for (const name of MAC_UNUSED_LIBRARIES) rmSync(join(staged, "Libraries", name), { force: true });
  return staged;
}

function readAppVersion(): string {
  try {
    const config = JSON.parse(readFileSync(join(desktop, "tauri.conf.json"), "utf8")) as {
      version?: string;
    };
    return config.version || "0.1.0";
  } catch {
    return "0.1.0";
  }
}

function resolveCefFile(cefRoot: string, name: string): string | null {
  for (const candidate of [
    join(cefRoot, name),
    join(cefRoot, "Release", name),
    join(cefRoot, "Resources", name),
  ]) {
    if (existsSync(candidate)) return candidate;
  }
  return null;
}

function walkFiles(root: string): string[] {
  const results: string[] = [];
  for (const entry of readdirSync(root, { withFileTypes: true })) {
    const full = join(root, entry.name);
    if (entry.isDirectory()) {
      results.push(...walkFiles(full));
    } else if (entry.isFile() || entry.isSymbolicLink()) {
      results.push(full);
    }
  }
  return results;
}

function signMacHelper(helperBundle: string, release: boolean) {
  const identity =
    (release
      ? process.env.APPLE_SIGNING_IDENTITY
      : process.env.APPLE_SIGNING_IDENTITY || process.env.MISTY_DEV_SIGNING_IDENTITY) || "-";
  execFileSync(
    "/usr/bin/codesign",
    [
      "--force",
      "--sign",
      identity,
      "--entitlements",
      helperEntitlements,
      ...(release && identity !== "-"
        ? ["--options", "runtime", "--timestamp"]
        : ["--timestamp=none"]),
      helperBundle,
    ],
    { stdio: "pipe" },
  );
  execFileSync("/usr/bin/codesign", ["--verify", "--strict", helperBundle], { stdio: "pipe" });
}

function stageMacHelpers(args: string[], bundle: string): Record<string, string> {
  const { binary, release } = buildCefHelperForBundle(args);
  const version = readAppVersion();
  const stageRoot = join(desktop, "target", "workers", "cef", bundle);
  const helperNames = CEF_HELPER_NAMES("misty-desktop");

  // Clean previous helper bundles while keeping universal binary output outside helper dirs.
  mkdirSync(stageRoot, { recursive: true });
  for (const entry of readdirSync(stageRoot)) {
    if (entry.endsWith(".app")) {
      rmSync(join(stageRoot, entry), { recursive: true, force: true });
    }
  }

  const files: Record<string, string> = {};
  for (const helperName of helperNames) {
    const helperBundle = join(stageRoot, `${helperName}.app`);
    const helperContents = join(helperBundle, "Contents");
    const helperMacOS = join(helperContents, "MacOS");
    mkdirSync(helperMacOS, { recursive: true });

    const helperExec = join(helperMacOS, helperName);
    copyFileSync(binary, helperExec, constants.COPYFILE_FICLONE);
    chmodSync(helperExec, 0o755);

    const helperInfo = {
      CFBundleName: helperName,
      CFBundleDisplayName: helperName,
      CFBundleExecutable: helperName,
      CFBundleIdentifier: "com.mistysys.desktop.helper",
      CFBundlePackageType: "APPL",
      CFBundleInfoDictionaryVersion: "6.0",
      CFBundleVersion: version,
      CFBundleShortVersionString: version,
      LSUIElement: "1",
    };
    execFileSync(
      "/usr/bin/plutil",
      ["-convert", "xml1", "-o", join(helperContents, "Info.plist"), "-"],
      { input: JSON.stringify(helperInfo) },
    );
    writeFileSync(join(helperContents, "PkgInfo"), "APPL????");

    if (process.platform === "darwin") {
      signMacHelper(helperBundle, release);
    }

    for (const absFile of walkFiles(helperBundle)) {
      const rel = relative(helperBundle, absFile).replaceAll("\\", "/");
      files[`Frameworks/${helperName}.app/${rel}`] = absFile;
    }
  }

  return files;
}

function appendConfig(args: string[], config: object): string[] {
  const at = args.includes("--") ? args.indexOf("--") : args.length;
  return [...args.slice(0, at), "--config", JSON.stringify(config), ...args.slice(at)];
}

/**
 * Injects CEF framework, helper apps, and runtime assets into Tauri `build` / `bundle` invocations.
 */
export function withCefBundle(args: string[], cefDir?: string): string[] {
  if (!["build", "bundle"].includes(args[0] ?? "")) return args;
  if (args.includes("--help") || args.includes("-h") || args.includes("--no-bundle")) return args;

  const { bundle } = agentsBuilds(args);
  const resolvedPlatform =
    bundle === "universal-apple-darwin"
      ? undefined
      : (() => {
          try {
            return resolveCefPlatform(process.platform, process.arch, bundle);
          } catch {
            return undefined;
          }
        })();
  const cefRoot = resolve(cefDir ?? process.env.CEF_PATH ?? defaultCefDir(resolvedPlatform));

  if (bundle.endsWith("-apple-darwin")) {
    const frameworkPath = join(cefRoot, "Chromium Embedded Framework.framework");
    if (!existsSync(frameworkPath)) {
      throw new Error(
        `Chromium Embedded Framework.framework not found at ${frameworkPath}. Run \`node tasks/cef_fetch.ts\` or set CEF_PATH.`,
      );
    }
    const helperFiles = stageMacHelpers(args, bundle);
    return appendConfig(args, {
      bundle: {
        macOS: {
          frameworks: [
            stageMacFramework(frameworkPath, join(desktop, "target", "workers", "cef", bundle)),
          ],
          files: helperFiles,
        },
      },
    });
  }

  if (bundle.includes("-unknown-linux-")) {
    const files: Record<string, string> = {};
    for (const name of LINUX_CEF_RUNTIME_FILES) {
      const src = resolveCefFile(cefRoot, name);
      if (src) files[`/usr/bin/${name}`] = src;
    }
    const localesDir = resolveCefFile(cefRoot, "locales");
    if (localesDir) {
      for (const entry of readdirSync(localesDir).filter(shipsLanguage)) {
        const src = join(localesDir, entry);
        files[`/usr/bin/locales/${entry}`] = src;
      }
    }
    if (!Object.keys(files).length) {
      throw new Error(
        `CEF Linux runtime files not found in ${cefRoot}. Run \`node tasks/cef_fetch.ts --platform ${resolvedPlatform ?? "linux64"}\` or set CEF_PATH.`,
      );
    }
    return appendConfig(args, {
      bundle: {
        linux: {
          appimage: {
            files,
          },
          deb: {
            files,
          },
          rpm: {
            files,
          },
        },
      },
    });
  }

  if (bundle.endsWith("-pc-windows-msvc")) {
    const resources: Record<string, string> = {};
    for (const name of WINDOWS_CEF_RUNTIME_FILES) {
      const src = resolveCefFile(cefRoot, name);
      if (src) resources[src] = name;
    }
    const bootstrapSrc = resolveCefFile(cefRoot, "bootstrap.exe");
    if (bootstrapSrc) {
      resources[bootstrapSrc] = "misty-desktop-bootstrap.exe";
    }
    const localesDir = resolveCefFile(cefRoot, "locales");
    if (localesDir) {
      for (const entry of readdirSync(localesDir).filter(shipsLanguage)) {
        resources[join(localesDir, entry)] = `locales/${entry}`;
      }
    }
    if (!Object.keys(resources).length) {
      throw new Error(
        `CEF Windows runtime files not found in ${cefRoot}. Run \`node tasks/cef_fetch.ts --platform ${resolvedPlatform ?? "windows64"}\` or set CEF_PATH.`,
      );
    }
    return appendConfig(args, {
      bundle: {
        resources,
      },
    });
  }

  return args;
}
