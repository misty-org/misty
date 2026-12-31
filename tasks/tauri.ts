import { spawn, spawnSync } from "node:child_process";
import { run } from "@tauri-apps/cli";
import { fileURLToPath } from "node:url";
import { prepareTauriDevelopment } from "./devSigning.ts";
import { prepareDesktopWorkers } from "./workerBundle.ts";
import { withBotComputer } from "./botComputer.ts";
import { withCefBundle } from "./cefBundle.ts";
import { ensureCefForTauri } from "./cefFetch.ts";
import { windowsResources } from "./windowsConpty.ts";
import { replaceOldBuilds } from "./replaceOldBuilds.ts";
import { stopDescendants, whenStranded } from "./stranded.ts";

let stopping = false;
async function stop(code: number) {
  if (stopping) return;
  stopping = true;
  if (process.platform !== "win32") await stopDescendants().catch(() => {});
  process.exit(code);
}
process.on("SIGTERM", () => void stop(128 + 15));
process.on("SIGHUP", () => void stop(128 + 1));
whenStranded(() => void stop(1));

try {
  replaceOldBuilds(fileURLToPath(new URL("../desktop/src-tauri/target", import.meta.url)));
} catch (error) {
  console.warn("Old builds couldn't be cleared:", error instanceof Error ? error.message : error);
}

try {
  if (
    !process.env.RUSTC_WRAPPER &&
    spawnSync("sccache", ["--version"], { stdio: "ignore" }).status === 0
  ) {
    process.env.RUSTC_WRAPPER = "sccache";
  }
  const args = process.argv.slice(2);
  const cefDir = await ensureCefForTauri(args);
  if (cefDir) {
    process.env.CEF_PATH = cefDir;
  }
  // Build misty-agents and misty-cef-helper together in one Cargo invocation on macOS dev so
  // shared dependencies are resolved and compiled once instead of sequentially.
  prepareDesktopWorkers(args, {
    includeCefHelper: process.platform === "darwin" && args[0] === "dev",
  });
  // Run the scan off the launcher event loop so large caches don't delay shutdown.
  let timer: NodeJS.Timeout | undefined;
  if (process.platform === "darwin" && args[0] === "dev") {
    const script = fileURLToPath(new URL("./replaceOldBuilds.ts", import.meta.url));
    timer = setInterval(
      () => {
        const child = spawn(process.execPath, [script, "--desktop-cache"], { stdio: "inherit" });
        child.on("error", (error) => console.warn("Desktop cache check failed", error));
      },
      30 * 60 * 1000,
    ).unref();
  }
  const resources = await windowsResources(args);
  try {
    // Signing in development needs the certificate that this finds first.
    const prepared = prepareTauriDevelopment(resources.args);
    const withBot = await withBotComputer(prepared);
    await run(withCefBundle(withBot, cefDir), "npm run tauri --");
  } finally {
    resources.cleanup();
    clearInterval(timer);
  }
} catch (error) {
  console.error(error instanceof Error ? error.message : error);
  process.exitCode = 1;
}
