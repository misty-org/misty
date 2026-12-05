import { run } from "@tauri-apps/cli";
import { fileURLToPath } from "node:url";
import { prepareTauriDevelopment } from "./dev_signing.ts";
import { buildAgentsProgram } from "./agents_program.ts";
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
  replaceOldBuilds(fileURLToPath(new URL("../src-tauri/target", import.meta.url)));
} catch (error) {
  console.warn("Old builds couldn't be cleared:", error instanceof Error ? error.message : error);
}

try {
  const args = process.argv.slice(2);
  buildAgentsProgram(args);
  await run(prepareTauriDevelopment(args), "npm run tauri --");
} catch (error) {
  console.error(error instanceof Error ? error.message : error);
  process.exitCode = 1;
}
