import { spawn } from "node:child_process";
import { run } from "@tauri-apps/cli";
import { fileURLToPath } from "node:url";
import { prepareTauriDevelopment } from "./dev_signing.ts";
import { prepareDesktopWorkers } from "./worker_bundle.ts";
import { withBotComputer } from "./bot_computer.ts";
import { buildCefHelper } from "./cef_helper.ts";
import { withCefBundle } from "./cef_bundle.ts";
import { ensureCefForTauri } from "./cef_fetch.ts";
import { windowsResources } from "./windows_conpty.ts";
import { replaceOldBuilds } from "./replace_old_builds.ts";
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
  const args = process.argv.slice(2);
  const cefDir = await ensureCefForTauri(args);
  if (cefDir) {
    process.env.CEF_PATH = cefDir;
  }
  prepareDesktopWorkers(args);
  buildCefHelper(args);
  // Run the scan off the launcher event loop so large caches don't delay shutdown.
  let timer: NodeJS.Timeout | undefined;
  if (process.platform === "darwin" && args[0] === "dev") {
    const script = fileURLToPath(new URL("./replace_old_builds.ts", import.meta.url));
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
