// The programs that run a Bot's own computer: Misty's helper, which is built here, and Microsandbox's program and
// kernel library, which are downloaded in the exact versions of bot_computer.json and refused with another hash.
//
//   node tasks/bot_computer.ts sources FOLDER    saves the source that has to be offered beside a release
import { execFileSync } from "node:child_process";
import { createHash } from "node:crypto";
import {
  chmodSync,
  constants,
  copyFileSync,
  existsSync,
  mkdirSync,
  mkdtempSync,
  readFileSync,
  renameSync,
  rmSync,
  writeFileSync,
} from "node:fs";
import { homedir } from "node:os";
import { basename, dirname, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";
import { agentsBuilds } from "./agentsProgram.ts";

const desktop = fileURLToPath(new URL("../desktop/src-tauri", import.meta.url));
const entitlements = join(desktop, "../../packaging/desktop/Entitlements.vm.plist");

interface Engine {
  version: string;
  source: string;
  targets: Record<string, Record<string, { file: string; sha256: string }>>;
  sources: string[];
}
type Image = { files: Record<string, { url: string; sha256: string }> };

const read = <T>(path: string) => JSON.parse(readFileSync(path, "utf8")) as T;
export const readEngine = () =>
  read<Engine>(fileURLToPath(new URL("./bot_computer.json", import.meta.url)));
const readImage = () => read<Image>(join(desktop, "vm", "image", "image.json"));

/** The kind of computer this build can bring one to. An app for both kinds of Mac brings it to Apple silicon. */
export function engineTarget(bundle: string, engine = readEngine()): string | undefined {
  const target = bundle === "universal-apple-darwin" ? "aarch64-apple-darwin" : bundle;
  return Object.hasOwn(engine.targets, target) ? target : undefined;
}

/**
 * Without a published system there is nothing these programs could start, so a build leaves them out until there is one.
 * MISTY_BOT_COMPUTER=1 puts them in anyway, to work on them.
 */
export function wantsBotComputer(target: string, image = readImage(), env = process.env): boolean {
  if (env.MISTY_BOT_COMPUTER === "1") return true;
  if (env.MISTY_BOT_COMPUTER === "0") return false;
  const file = image.files[target.startsWith("aarch64") ? "arm64" : "x86_64"];
  return Boolean(file && /^https:/.test(file.url) && /^[a-f0-9]{64}$/.test(file.sha256));
}

const hashOf = (bytes: Uint8Array) => createHash("sha256").update(bytes).digest("hex");

async function download(url: string): Promise<Uint8Array> {
  const answer = await fetch(url);
  if (!answer.ok) throw new Error(`${url} answered ${answer.status}.`);
  return new Uint8Array(await answer.arrayBuffer());
}

/** Gets one file, or takes the one that is already here. Either is used only with the right hash. */
export async function fetchPinned(url: string, sha256: string, to: string, get = download) {
  if (existsSync(to) && hashOf(readFileSync(to)) === sha256) return to;
  const bytes = await get(url);
  const found = hashOf(bytes);
  if (found !== sha256)
    throw new Error(`${url} isn't the file Misty expects: ${found} instead of ${sha256}.`);
  mkdirSync(dirname(to), { recursive: true });
  const part = `${to}.${process.pid}.part`;
  try {
    writeFileSync(part, bytes);
    renameSync(part, to);
  } finally {
    rmSync(part, { force: true });
  }
  return to;
}

function buildHelper(target: string, release: boolean): string {
  const folder = join(desktop, "vm");
  execFileSync(
    "cargo",
    [
      "build",
      "--locked",
      "--manifest-path",
      join(folder, "Cargo.toml"),
      "--target",
      target,
      ...(release ? ["--release"] : []),
    ],
    { stdio: "inherit", env: { ...process.env, CARGO_TARGET_DIR: join(folder, "target") } },
  );
  return join(folder, "target", target, release ? "release" : "debug", "misty-vm");
}

/**
 * Tauri doesn't sign files that are only copied into the app, and it would give every program the app's own rights.
 * So they are signed here, and only `msb` may start virtual machines.
 */
export function signArguments(
  name: string,
  file: string,
  identity: string,
  release: boolean,
): string[] {
  return [
    "--force",
    "--sign",
    identity,
    "--identifier",
    `com.mistysys.desktop.bot-computer.${name.replace(/^lib|\.5\.dylib$/g, "")}`,
    ...(name === "msb" ? ["--entitlements", entitlements] : []),
    ...(release && identity !== "-"
      ? ["--options", "runtime", "--timestamp"]
      : ["--timestamp=none"]),
    file,
  ];
}

/** Where each file goes in the app, so that misty-agents finds it. */
export function bundleConfig(names: readonly string[], folder: string): object {
  const mac = names.includes("libkrunfw.5.dylib");
  const files = Object.fromEntries(
    names.map((name) => {
      const place = name.startsWith("lib")
        ? mac
          ? "Frameworks"
          : "/usr/lib/misty"
        : mac
          ? "MacOS"
          : "/usr/bin";
      return [`${place}/${name}`, join(folder, name)];
    }),
  );
  return { bundle: mac ? { macOS: { files } } : { linux: { appimage: { files } } } };
}

/** Prepares the files, and adds them to what Tauri is told. A build for a computer that can't have one stays as it was. */
export async function withBotComputer(args: string[]): Promise<string[]> {
  if (!["dev", "build", "bundle"].includes(args[0] ?? "")) return args;
  if (args.includes("--help") || args.includes("-h")) return args;
  const { bundle, release } = agentsBuilds(args);
  const engine = readEngine();
  const target = engineTarget(bundle, engine);
  if (!target || !wantsBotComputer(target)) return args;

  const cache = join(homedir(), ".cache", "misty-bot-computer", engine.version);
  const folder = join(desktop, "target", "workers", "bot-computer", target);
  mkdirSync(folder, { recursive: true });
  const staging = mkdtempSync(join(folder, ".staging-"));
  const names = ["misty-vm", ...Object.keys(engine.targets[target]!)];
  try {
    const from: Record<string, string> = { "misty-vm": buildHelper(target, release) };
    for (const [name, { file, sha256 }] of Object.entries(engine.targets[target]!))
      from[name] = await fetchPinned(engine.source + file, sha256, join(cache, file));
    for (const name of names) {
      const staged = join(staging, name);
      copyFileSync(from[name]!, staged, constants.COPYFILE_FICLONE);
      chmodSync(staged, 0o755);
      if (process.platform === "darwin" && target.endsWith("-apple-darwin")) {
        const identity =
          (release ? process.env.APPLE_SIGNING_IDENTITY : process.env.MISTY_DEV_SIGNING_IDENTITY) ||
          "-";
        execFileSync("/usr/bin/codesign", signArguments(name, staged, identity, release), {
          stdio: "pipe",
        });
        execFileSync("/usr/bin/codesign", ["--verify", "--strict", staged], { stdio: "pipe" });
      }
      renameSync(staged, join(folder, name));
    }
  } finally {
    rmSync(staging, { recursive: true, force: true });
  }
  if (args[0] === "dev") {
    // misty-agents looks beside itself. A running one keeps the old file, which is replaced and never written over.
    const beside = [join(desktop, "target", "debug"), join(desktop, "target", target, "debug")];
    for (const place of beside.filter((path) => existsSync(path)))
      for (const name of names) {
        const part = join(place, `.${name}.${process.pid}`);
        copyFileSync(join(folder, name), part, constants.COPYFILE_FICLONE);
        renameSync(part, join(place, name));
      }
    return args;
  }
  const at = args.includes("--") ? args.indexOf("--") : args.length;
  const config = JSON.stringify(bundleConfig(names, folder));
  return [...args.slice(0, at), "--config", config, ...args.slice(at)];
}

/** The kernel is under the GPL and its library under the LGPL: whoever gets the app may have their source. */
async function saveSources(folder: string) {
  mkdirSync(folder, { recursive: true });
  for (const url of readEngine().sources) {
    const [, owner = ""] = /github\.com\/[^/]+\/([^/]+)/.exec(url) ?? [];
    const to = join(folder, owner ? `${owner}-${basename(url)}` : basename(url));
    const bytes = await download(url);
    writeFileSync(to, bytes);
    console.log(`${hashOf(bytes)}  ${to}`);
  }
}

if (import.meta.main) {
  try {
    const [what, folder, ...more] = process.argv.slice(2);
    if (what !== "sources" || !folder || more.length)
      throw new Error("Usage: node tasks/bot_computer.ts sources FOLDER");
    await saveSources(resolve(folder));
  } catch (error) {
    console.error(error instanceof Error ? error.message : error);
    process.exitCode = 1;
  }
}
