import { execFileSync } from "node:child_process";
import { join } from "node:path";
import { fileURLToPath } from "node:url";
import { agentsBuilds } from "./agents_program.ts";

const tauri = fileURLToPath(new URL("../desktop/src-tauri", import.meta.url));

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

export function buildCefHelper(args: string[]) {
  if (process.platform !== "darwin" || args[0] !== "dev") return;
  if (args.includes("--help") || args.includes("-h")) return;
  const { release, targets } = agentsBuilds(args);
  const options = args.slice(0, args.includes("--") ? args.indexOf("--") : undefined);
  const explicitTarget =
    Boolean(process.env.CARGO_BUILD_TARGET) ||
    options.some((arg) => arg === "-t" || arg === "--target" || arg.startsWith("--target="));
  for (const target of targets) {
    execFileSync("cargo", cefHelperArgs(target, release, explicitTarget), {
      stdio: "inherit",
      env: { ...process.env, CARGO_TARGET_DIR: join(tauri, "target") },
    });
  }
}
