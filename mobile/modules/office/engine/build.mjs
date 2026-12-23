// Builds the Docs, Sheets and Slides engines in packages/office for iPhones and the simulator, as the
// framework the app links. Run it once after cloning, and again after changing an engine:
//   npm run engines            both
//   npm run engines -- --sim   the simulator only, which is quicker
import { execFileSync } from "node:child_process";
import { rmSync } from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";

const here = path.dirname(fileURLToPath(import.meta.url));
const office = path.resolve(here, "../../../../packages/office");
const framework = path.resolve(here, "../ios/MistyOfficeEngine.xcframework");
const targets = process.argv.includes("--sim") ? ["aarch64-apple-ios-sim"] : ["aarch64-apple-ios", "aarch64-apple-ios-sim"];
const run = (command, args) =>
  execFileSync(command, args, { cwd: office, stdio: "inherit", env: { ...process.env, IPHONEOS_DEPLOYMENT_TARGET: "16.4" } });

for (const target of targets)
  run("cargo", ["rustc", "--locked", "--release", "--features", "phone", "--target", target, "--crate-type", "staticlib"]);
rmSync(framework, { recursive: true, force: true });
run("xcodebuild", [
  "-create-xcframework",
  ...targets.flatMap((target) => ["-library", path.join(office, "target", target, "release/libmisty_office.a"), "-headers", path.join(here, "include")]),
  "-output",
  framework,
]);
