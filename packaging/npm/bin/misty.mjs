#!/usr/bin/env node
import { spawnSync } from "node:child_process";
import { existsSync } from "node:fs";
import { homedir, platform } from "node:os";
import { basename, join } from "node:path";

function findHostBinary() {
  const envBin = process.env.MISTY_AGENTS_BIN;
  if (envBin && existsSync(envBin)) return envBin;
  const home = homedir();
  const exe = platform() === "win32" ? "misty-agents.exe" : "misty-agents";
  const candidates = [
    join(home, ".local", "bin", exe),
    join(home, ".misty", "bin", exe),
    "/Applications/Misty.app/Contents/MacOS/misty-agents",
    "/usr/local/bin/misty-agents",
    "/usr/bin/misty-agents",
  ];
  for (const candidate of candidates) {
    if (existsSync(candidate)) return candidate;
  }
  return exe;
}

const args = process.argv.slice(2);
const invokedAs = basename(process.argv[1] || "").replace(/\.(?:m?js|cmd|ps1|exe)$/i, "");
let forwardArgs;
if (invokedAs === "misty-host") {
  forwardArgs = args[0] === "host" ? args : ["host", ...args];
} else if (args[0] === "host" || args[0] === "api") {
  forwardArgs = args;
} else {
  // `misty-agents` dispatches on argv[0] (`misty` -> `api::cli`, `misty-agents` -> subcommand).
  // Since we exec `misty-agents` directly, route user/API commands through `misty-agents api ...`.
  forwardArgs = ["api", ...args];
}

const bin = findHostBinary();
const res = spawnSync(bin, forwardArgs, { stdio: "inherit" });
if (res.error) {
  console.error(
    `Could not launch ${bin}: ${res.error.message}\nInstall Misty desktop or run the headless installer: curl -fsSL https://raw.githubusercontent.com/misty-org/misty/main/packaging/scripts/install-linux-host.sh | sh`,
  );
  process.exit(1);
}
process.exit(res.status ?? 0);
