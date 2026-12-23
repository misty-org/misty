import { spawn } from "node:child_process";
import { existsSync } from "node:fs";
import { homedir } from "node:os";
import { join } from "node:path";
import { run } from "@tauri-apps/cli";
import { fileURLToPath } from "node:url";
import { prepareTauriDevelopment } from "./dev_signing.ts";
import { prepareDesktopWorkers } from "./worker_bundle.ts";
import { buildCefHelper } from "./cef_helper.ts";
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

if (!process.env.CEF_PATH) {
  const defaultCefPath = join(homedir(), ".local", "share", "cef");
  if (existsSync(join(defaultCefPath, "archive.json"))) {
    process.env.CEF_PATH = defaultCefPath;
  }
}

try {
  const args = process.argv.slice(2);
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
    await run(prepareTauriDevelopment(resources.args), "npm run tauri --");
  } finally {
    resources.cleanup();
    clearInterval(timer);
  }
} catch (error) {
  console.error(error instanceof Error ? error.message : error);
  process.exitCode = 1;
}
