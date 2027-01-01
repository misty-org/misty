// Gets the release of nah that misty-agents carries, and checks it against the checksums in nah.json.
// node scripts/nahFetch.ts [target...]
import { execFileSync } from "node:child_process";
import { createHash } from "node:crypto";
import {
  existsSync,
  mkdirSync,
  mkdtempSync,
  readFileSync,
  renameSync,
  rmSync,
  writeFileSync,
} from "node:fs";
import { join } from "node:path";
import { fileURLToPath, pathToFileURL } from "node:url";
import { gzipSync } from "node:zlib";

interface Manifest {
  version: string;
  source: string;
  programs: Record<string, { archive: string; sha256: string; program: string }>;
}

const manifest = JSON.parse(
  readFileSync(new URL("./nah.json", import.meta.url), "utf8"),
) as Manifest;
/** build.rs of misty-agents looks here. */
const home = fileURLToPath(new URL("../desktop/src-tauri/target/nah", import.meta.url));

const sha256 = (bytes: Uint8Array) => createHash("sha256").update(bytes).digest("hex");

/** nah's Linux programs run with any C library. Windows on Arm runs the one for x64. */
export function nahFor(target: string) {
  const name =
    target === "aarch64-pc-windows-msvc"
      ? "x86_64-pc-windows-msvc"
      : target.replace(/-linux-(gnu|musl)$/, "-linux");
  const program = manifest.programs[name];
  if (!program) throw new Error(`There is no nah for ${target}.`);
  return program;
}

export async function fetchNah(target: string) {
  const { archive, sha256: expected, program } = nahFor(target);
  const folder = join(home, target);
  const stamp = join(folder, "nah.sha256");
  if (existsSync(join(folder, "nah.gz")) && existsSync(stamp)) {
    if (readFileSync(stamp, "utf8") === program) return;
  }
  const response = await fetch(`${manifest.source}/${archive}`);
  if (!response.ok) throw new Error(`Couldn't get ${archive}: ${response.status}`);
  const packed = Buffer.from(await response.arrayBuffer());
  if (sha256(packed) !== expected) throw new Error(`${archive} isn't the file it should be.`);

  mkdirSync(home, { recursive: true });
  const staging = mkdtempSync(join(home, ".new-"));
  try {
    writeFileSync(join(staging, archive), packed);
    // Windows' own tar opens zip files too. Elsewhere that takes unzip.
    const zip = archive.endsWith(".zip") && process.platform !== "win32";
    const name = archive.endsWith(".zip") ? "nah.exe" : "nah";
    execFileSync(zip ? "unzip" : "tar", zip ? ["-q", archive] : ["-xf", archive], { cwd: staging });
    const bytes = readFileSync(join(staging, name));
    if (sha256(bytes) !== program) throw new Error(`The program in ${archive} isn't nah's.`);
    const ready = join(staging, "ready");
    mkdirSync(ready);
    writeFileSync(join(ready, "nah.gz"), gzipSync(bytes, { level: 9 }));
    writeFileSync(join(ready, "nah.sha256"), program);
    rmSync(folder, { recursive: true, force: true });
    renameSync(ready, folder);
  } finally {
    rmSync(staging, { recursive: true, force: true });
  }
}

if (process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href) {
  const host = () =>
    /^host: (.+)$/m.exec(execFileSync("rustc", ["-vV"], { encoding: "utf8" }))?.[1] ?? "";
  const targets = process.argv.slice(2);
  for (const target of targets.length ? targets : [host()]) await fetchNah(target);
}
