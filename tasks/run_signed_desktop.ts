import { execve } from "node:process";
import { resolve, basename } from "node:path";
import { fileURLToPath } from "node:url";
import { signDevelopmentBinary } from "./dev_signing.ts";
import { prepareDevelopmentBundle } from "./dev_app_bundle.ts";

try {
  const [executable, ...args] = process.argv.slice(2);
  const identity = process.env.MISTY_DEV_SIGNING_IDENTITY;
  if (
    process.platform !== "darwin" ||
    !executable ||
    !identity ||
    !/^[a-f0-9]{40}$/i.test(identity)
  ) {
    throw new Error(
      "Missing stable macOS development signing identity; launch with `npm run tauri dev`.",
    );
  }
  const binary = resolve(executable);
  if (basename(binary) !== "misty-desktop") {
    throw new Error("The Misty development runner only signs misty-desktop.");
  }
  const app = prepareDevelopmentBundle(binary);
  const entitlements = fileURLToPath(
    new URL("../desktop/src-tauri/packaging/Entitlements.plist", import.meta.url),
  );
  const helperEntitlements = fileURLToPath(
    new URL("../desktop/src-tauri/packaging/Entitlements.helper.plist", import.meta.url),
  );
  for (const helper of app.helperBundles) {
    signDevelopmentBinary(helper, identity, helperEntitlements);
  }
  signDevelopmentBinary(app.bundle, identity, entitlements);
  const environment = Object.fromEntries(
    Object.entries(process.env).filter(
      (entry): entry is [string, string] => entry[1] !== undefined,
    ),
  );
  execve(app.executable, [app.executable, ...args], environment);
} catch (error) {
  console.error(error instanceof Error ? error.message : error);
  process.exitCode = 1;
}
