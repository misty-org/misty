import { execFileSync } from "node:child_process";
import { createHash } from "node:crypto";
import {
  createReadStream,
  createWriteStream,
  existsSync,
  mkdirSync,
  mkdtempSync,
  readdirSync,
  readFileSync,
  renameSync,
  rmSync,
  statSync,
  writeFileSync,
} from "node:fs";
import { homedir, tmpdir } from "node:os";
import { dirname, join, resolve } from "node:path";
import { Readable } from "node:stream";
import { pipeline } from "node:stream/promises";
import { fileURLToPath } from "node:url";

export type CefPlatformKey =
  | "macosarm64"
  | "macosx64"
  | "windows64"
  | "windowsarm64"
  | "linux64"
  | "linuxarm64";

export interface CefPlatformAsset {
  cargoTarget: string;
  archive: string;
  url: string;
  sha256: string;
}

export interface CefManifest {
  version: string;
  cefCrateVersion: string;
  source: string;
  codecs: {
    proprietaryCodecs: boolean;
    ffmpegBranding: string;
    widevineHooks: boolean;
    hevc: boolean;
  };
  platforms: Record<CefPlatformKey, CefPlatformAsset>;
}

export const STAMP_FILE = ".misty-cef-sha256";
const MANIFEST_PATH = fileURLToPath(new URL("./cef_manifest.json", import.meta.url));

export function readCefManifest(path = MANIFEST_PATH): CefManifest {
  return JSON.parse(readFileSync(path, "utf8")) as CefManifest;
}

export function resolveCefPlatform(
  platform: NodeJS.Platform = process.platform,
  arch: string = process.arch,
  explicitTarget?: string,
): CefPlatformKey {
  if (explicitTarget) {
    const normalized = explicitTarget.trim();
    const byTarget: Record<string, CefPlatformKey> = {
      "aarch64-apple-darwin": "macosarm64",
      "x86_64-apple-darwin": "macosx64",
      "x86_64-pc-windows-msvc": "windows64",
      "aarch64-pc-windows-msvc": "windowsarm64",
      "x86_64-unknown-linux-gnu": "linux64",
      "aarch64-unknown-linux-gnu": "linuxarm64",
      macosarm64: "macosarm64",
      macosx64: "macosx64",
      windows64: "windows64",
      windowsarm64: "windowsarm64",
      linux64: "linux64",
      linuxarm64: "linuxarm64",
    };
    const matched = byTarget[normalized];
    if (!matched) throw new Error(`Unsupported CEF target '${explicitTarget}'.`);
    return matched;
  }

  if (platform === "darwin") {
    if (arch === "arm64") return "macosarm64";
    if (arch === "x64") return "macosx64";
  } else if (platform === "win32") {
    if (arch === "x64") return "windows64";
    if (arch === "arm64") return "windowsarm64";
  } else if (platform === "linux") {
    if (arch === "x64") return "linux64";
    if (arch === "arm64") return "linuxarm64";
  }
  throw new Error(`Unsupported host platform for CEF: ${platform}/${arch}`);
}

export function defaultCefDir(platformKey?: CefPlatformKey): string {
  if (process.env.CEF_PATH) return resolve(process.env.CEF_PATH);
  const base = join(homedir(), ".local", "share", "cef");
  if (!platformKey || platformKey === resolveCefPlatform()) return base;
  return join(base, platformKey);
}

export function isCefInstalled(destDir: string, asset: CefPlatformAsset): boolean {
  const stampPath = join(destDir, STAMP_FILE);
  const archiveJsonPath = join(destDir, "archive.json");
  if (!existsSync(stampPath) || !existsSync(archiveJsonPath)) return false;
  try {
    const stamp = readFileSync(stampPath, "utf8").trim().toLowerCase();
    if (stamp !== asset.sha256.toLowerCase()) return false;
    const meta = JSON.parse(readFileSync(archiveJsonPath, "utf8")) as {
      type?: string;
      name?: string;
    };
    return meta.type === "minimal" && meta.name === asset.archive;
  } catch {
    return false;
  }
}

export async function hashFile(filePath: string): Promise<{ sha256: string; sha1: string }> {
  const sha256 = createHash("sha256");
  const sha1 = createHash("sha1");
  await new Promise<void>((resolvePromise, reject) => {
    const stream = createReadStream(filePath);
    stream.on("data", (chunk) => {
      sha256.update(chunk);
      sha1.update(chunk);
    });
    stream.on("error", reject);
    stream.on("end", () => resolvePromise());
  });
  return { sha256: sha256.digest("hex"), sha1: sha1.digest("hex") };
}

export function writeCefMetadata(destDir: string, asset: CefPlatformAsset, sha1: string) {
  const archiveJson = {
    type: "minimal",
    name: asset.archive,
    sha1,
  };
  writeFileSync(join(destDir, "archive.json"), `${JSON.stringify(archiveJson, null, 2)}\n`);
  writeFileSync(join(destDir, STAMP_FILE), `${asset.sha256.toLowerCase()}\n`);
}

function flattenExtractedRoot(extractDir: string): string {
  const entries = readdirSync(extractDir).filter((name) => !name.startsWith("."));
  if (entries.length === 1) {
    const only = join(extractDir, entries[0]);
    if (statSync(only).isDirectory()) return only;
  }
  return extractDir;
}

/**
 * Normalizes a raw CEF minimal archive tree (`Release/`, `Resources/`, `include/`, ...)
 * into the flat `CEF_PATH` layout expected by `cef-dll-sys` / `download-cef` and Misty's
 * bundling scripts across macOS, Windows, and Linux.
 */
export function normalizeCefLayout(
  extractedDir: string,
  platformKey: CefPlatformKey,
  outDir: string,
) {
  const releaseDir = join(extractedDir, "Release");
  if (!existsSync(releaseDir)) {
    renameSync(extractedDir, outDir);
    return;
  }
  renameSync(releaseDir, outDir);

  if (!platformKey.startsWith("macos")) {
    const resourcesDir = join(extractedDir, "Resources");
    if (existsSync(resourcesDir)) {
      for (const entry of readdirSync(resourcesDir)) {
        const dst = join(outDir, entry);
        if (!existsSync(dst)) renameSync(join(resourcesDir, entry), dst);
      }
    }
  }

  for (const name of ["CMakeLists.txt", "cmake", "include", "libcef_dll", "CREDITS.html", "LICENSE.txt"]) {
    const src = join(extractedDir, name);
    const dst = join(outDir, name);
    if (existsSync(src) && !existsSync(dst)) renameSync(src, dst);
  }
}

function extractTarBz2(archivePath: string, extractDir: string) {
  execFileSync("tar", ["-xjf", archivePath, "-C", extractDir], { stdio: "inherit" });
}

async function downloadFile(url: string, destination: string) {
  const response = await fetch(url, { redirect: "follow" });
  if (!response.ok || !response.body) {
    throw new Error(`Failed to download CEF archive (${response.status} ${response.statusText}): ${url}`);
  }
  const stream = Readable.fromWeb(response.body as Parameters<typeof Readable.fromWeb>[0]);
  await pipeline(stream, createWriteStream(destination));
}

export interface EnsureCefOptions {
  target?: string;
  destDir?: string;
  force?: boolean;
  manifest?: CefManifest;
  downloadFn?: (url: string, dest: string) => Promise<void>;
  extractFn?: (archivePath: string, extractDir: string) => void;
}

export async function ensureCefDistribution(options: EnsureCefOptions = {}): Promise<{
  dir: string;
  platform: CefPlatformKey;
  asset: CefPlatformAsset;
  downloaded: boolean;
}> {
  const manifest = options.manifest ?? readCefManifest();
  const platformKey = resolveCefPlatform(process.platform, process.arch, options.target);
  const asset = manifest.platforms[platformKey];
  if (!asset) throw new Error(`CEF manifest has no entry for platform '${platformKey}'.`);
  const destDir = resolve(options.destDir ?? defaultCefDir(platformKey));

  if (!options.force && isCefInstalled(destDir, asset)) {
    return { dir: destDir, platform: platformKey, asset, downloaded: false };
  }

  mkdirSync(dirname(destDir), { recursive: true });
  const stagingRoot = mkdtempSync(join(dirname(destDir), ".misty-cef-fetch-"));
  try {
    const archivePath = join(stagingRoot, asset.archive);
    const extractDir = join(stagingRoot, "extract");
    mkdirSync(extractDir, { recursive: true });

    console.log(
      `[cef-fetch] Downloading proprietary-codec CEF ${manifest.version} (${platformKey})...`,
    );
    await (options.downloadFn ?? downloadFile)(asset.url, archivePath);

    const { sha256, sha1 } = await hashFile(archivePath);
    if (sha256.toLowerCase() !== asset.sha256.toLowerCase()) {
      throw new Error(
        `CEF archive SHA-256 mismatch for ${asset.archive}: expected ${asset.sha256}, got ${sha256}`,
      );
    }

    console.log(`[cef-fetch] Verified SHA-256 (${sha256.slice(0, 12)}...). Extracting...`);
    (options.extractFn ?? extractTarBz2)(archivePath, extractDir);

    const extractedRoot = flattenExtractedRoot(extractDir);
    const contentDir = join(stagingRoot, "normalized");
    normalizeCefLayout(extractedRoot, platformKey, contentDir);
    writeCefMetadata(contentDir, asset, sha1);

    const backupDir = existsSync(destDir)
      ? join(dirname(destDir), `.cef-backup-${process.pid}-${Date.now()}`)
      : null;
    if (backupDir) renameSync(destDir, backupDir);
    try {
      renameSync(contentDir, destDir);
      if (backupDir) rmSync(backupDir, { recursive: true, force: true });
    } catch (error) {
      if (backupDir && !existsSync(destDir)) {
        try {
          renameSync(backupDir, destDir);
        } catch {
          // Best-effort restore of previous CEF directory.
        }
      }
      throw error;
    }

    console.log(`[cef-fetch] Ready at ${destDir}`);
    return { dir: destDir, platform: platformKey, asset, downloaded: true };
  } finally {
    rmSync(stagingRoot, { recursive: true, force: true });
  }
}

export async function ensureCefForTauri(args: string[]): Promise<string | undefined> {
  if (args.includes("--help") || args.includes("-h")) return undefined;
  if (process.env.MISTY_CEF_SKIP_FETCH === "1") {
    const existing = defaultCefDir();
    return existsSync(join(existing, "archive.json")) ? existing : undefined;
  }

  let explicitTarget = process.env.CARGO_BUILD_TARGET;
  for (let i = 0; i < args.length; i += 1) {
    const arg = args[i];
    if (arg === "--") break;
    if ((arg === "-t" || arg === "--target") && args[i + 1]) {
      explicitTarget = args[i + 1];
      break;
    }
    if (arg.startsWith("--target=")) {
      explicitTarget = arg.slice("--target=".length);
      break;
    }
  }

  // If the caller explicitly set CEF_PATH to a custom pre-populated build, respect it unless forced.
  if (process.env.CEF_PATH && existsSync(join(process.env.CEF_PATH, "archive.json"))) {
    return resolve(process.env.CEF_PATH);
  }

  const result = await ensureCefDistribution({
    target: explicitTarget && explicitTarget !== "universal-apple-darwin" ? explicitTarget : undefined,
  });
  return result.dir;
}

if (import.meta.main) {
  const argv = process.argv.slice(2);
  let target: string | undefined;
  let destDir: string | undefined;
  let force = false;
  let checkOnly = false;
  let printEnv = false;

  for (let i = 0; i < argv.length; i += 1) {
    const arg = argv[i];
    if ((arg === "--target" || arg === "--platform" || arg === "-t") && argv[i + 1]) {
      target = argv[++i];
    } else if (arg === "--dest" && argv[i + 1]) {
      destDir = argv[++i];
    } else if (arg === "--force") {
      force = true;
    } else if (arg === "--check") {
      checkOnly = true;
    } else if (arg === "--print-env") {
      printEnv = true;
    } else if (arg === "--help" || arg === "-h") {
      console.log(
        "Usage: node tasks/cef_fetch.ts [--target <triple|platform>] [--dest <dir>] [--force] [--check] [--print-env]",
      );
      process.exit(0);
    }
  }

  const manifest = readCefManifest();
  const platformKey = resolveCefPlatform(process.platform, process.arch, target);
  const asset = manifest.platforms[platformKey];
  const resolvedDest = resolve(destDir ?? defaultCefDir(platformKey));

  if (checkOnly) {
    const ok = isCefInstalled(resolvedDest, asset);
    console.log(
      JSON.stringify({ ok, dir: resolvedDest, platform: platformKey, version: manifest.version }),
    );
    if (!ok) process.exitCode = 1;
  } else {
    const result = await ensureCefDistribution({ target, destDir: resolvedDest, force });
    if (printEnv) console.log(`CEF_PATH=${result.dir}`);
  }
}
