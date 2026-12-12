import { execFileSync } from "node:child_process";
import { copyFileSync, existsSync, mkdirSync } from "node:fs";
import { join } from "node:path";
import { fileURLToPath } from "node:url";

const tauri = fileURLToPath(new URL("../src-tauri", import.meta.url));

function targetOf(args: string[]): string | undefined {
  for (const [index, arg] of args.entries()) {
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
  const release = args[0] === "build" && !args.includes("--debug");
  const asked = targetOf(args) ?? host();
  const targets =
    asked === "universal-apple-darwin" ? ["aarch64-apple-darwin", "x86_64-apple-darwin"] : [asked];
  return { release, targets, bundle: asked };
}

export function cargoArgs(target: string, release: boolean, explicitTarget: boolean): string[] {
  const cargo = [
    "build",
    "--manifest-path",
    join(tauri, "Cargo.toml"),
    "-p",
    "agents",
    "--bin",
    "misty-agents",
  ];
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

export function buildAgentsProgram(args: string[]): void {
  if (args[0] !== "dev" && args[0] !== "build") return;
  if (args.includes("--help") || args.includes("-h")) return;
  const { release, targets, bundle } = agentsBuilds(args);
  const built: string[] = [];
  const zig = zigFor(process.env, brewZigPrefix);
  const env = zig ? { ...process.env, ZIG: zig } : process.env;
  for (const target of targets) {
    execFileSync("cargo", cargoArgs(target, release, Boolean(targetOf(args))), {
      stdio: "inherit",
      env,
    });
    const folder = join(
      tauri,
      "target",
      ...(targetOf(args) ? [target] : []),
      release ? "release" : "debug",
    );
    built.push(join(folder, target.includes("windows") ? "misty-agents.exe" : "misty-agents"));
  }
  const suffix = bundle.includes("windows") ? ".exe" : "";
  const workers = join(tauri, "target", "workers");
  mkdirSync(workers, { recursive: true });
  const placed = join(workers, `misty-agents-${bundle}${suffix}`);
  if (built.length > 1) {
    execFileSync("lipo", ["-create", "-output", placed, ...built], { stdio: "inherit" });
  } else {
    copyFileSync(built[0], placed);
  }
}
