import { execFileSync } from "node:child_process";
import { mkdirSync, rmSync } from "node:fs";
import { join } from "node:path";
import { fileURLToPath } from "node:url";
import { agentsBuilds } from "./agents_program.ts";

const tauri = fileURLToPath(new URL("../desktop/src-tauri", import.meta.url));

export function CEF_HELPER_NAMES(program: string): string[] {
  return [
    `${program} Helper`,
    `${program} Helper (GPU)`,
    `${program} Helper (Renderer)`,
    `${program} Helper (Plugin)`,
    `${program} Helper (Alerts)`,
  ];
}

export function cefHelperArgs(target: string, release: boolean, explicitTarget: boolean): string[] {
  return [
    "build",
    "--locked",
    "--manifest-path",
    join(tauri, "Cargo.toml"),
    "-p",
    "misty-cef",
    "--bin",
    "misty-cef-helper",
    ...(release ? ["--release"] : []),
    ...(explicitTarget ? ["--target", target] : []),
  ];
}

function hasExplicitTarget(args: string[]): boolean {
  const options = args.slice(0, args.includes("--") ? args.indexOf("--") : undefined);
  return (
    Boolean(process.env.CARGO_BUILD_TARGET) ||
    options.some((arg) => arg === "-t" || arg === "--target" || arg.startsWith("--target="))
  );
}

export function buildCefHelper(args: string[]) {
  if (process.platform !== "darwin" || args[0] !== "dev") return;
  if (args.includes("--help") || args.includes("-h")) return;
  const { release, targets } = agentsBuilds(args);
  const explicitTarget = hasExplicitTarget(args);
  for (const target of targets) {
    execFileSync("cargo", cefHelperArgs(target, release, explicitTarget), {
      stdio: "inherit",
      env: { ...process.env, CARGO_TARGET_DIR: join(tauri, "target") },
    });
  }
}

export function buildCefHelperForBundle(args: string[]): {
  binary: string;
  release: boolean;
  bundle: string;
} {
  const { release, targets, bundle } = agentsBuilds(args);
  const explicitTarget = hasExplicitTarget(args) || targets.length > 1;
  const targetDir = join(tauri, "target");
  const profileDir = release ? "release" : "debug";
  const built: string[] = [];

  for (const target of targets) {
    execFileSync("cargo", cefHelperArgs(target, release, explicitTarget), {
      stdio: "inherit",
      env: { ...process.env, CARGO_TARGET_DIR: targetDir },
    });
    built.push(
      join(targetDir, ...(explicitTarget ? [target] : []), profileDir, "misty-cef-helper"),
    );
  }

  if (bundle === "universal-apple-darwin") {
    const outDir = join(targetDir, "workers", "cef", "universal-apple-darwin");
    mkdirSync(outDir, { recursive: true });
    const universal = join(outDir, "misty-cef-helper");
    rmSync(universal, { force: true });
    execFileSync("/usr/bin/lipo", ["-create", "-output", universal, ...built], {
      stdio: "inherit",
    });
    return { binary: universal, release, bundle };
  }

  return { binary: built[0], release, bundle };
}
