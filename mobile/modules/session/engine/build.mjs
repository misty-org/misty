// Builds the sign-in engine in packages/session for iPhones and the simulator, as the framework the
// app links. Run it once after cloning, and again after changing the engine:
//   node modules/session/engine/build.mjs         both
//   node modules/session/engine/build.mjs --sim   the simulator only, which is quicker
import { execFileSync } from "node:child_process";
import { rmSync } from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";

const here = path.dirname(fileURLToPath(import.meta.url));
const session = path.resolve(here, "../../../../packages/session");
const framework = path.resolve(here, "../ios/MistySessionEngine.xcframework");
const targets = process.argv.includes("--sim") ? ["aarch64-apple-ios-sim"] : ["aarch64-apple-ios", "aarch64-apple-ios-sim"];
const run = (command, args) =>
  execFileSync(command, args, { cwd: session, stdio: "inherit", env: { ...process.env, IPHONEOS_DEPLOYMENT_TARGET: "16.4" } });

for (const target of targets) run("cargo", ["rustc", "--locked", "--release", "--target", target, "--crate-type", "staticlib"]);
rmSync(framework, { recursive: true, force: true });
run("xcodebuild", [
  "-create-xcframework",
  ...targets.flatMap((target) => ["-library", path.join(session, "target", target, "release/libmisty_session.a"), "-headers", path.join(here, "include")]),
  "-output",
  framework,
]);
