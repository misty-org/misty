// Builds the sign-in engine in mobile/modules/session/engine/crate for phones: the framework the iOS app links, and the
// library the Android app loads. Run it once after cloning, and again after changing the engine:
//   node modules/session/engine/build.mjs             iPhones and the simulator
//   node modules/session/engine/build.mjs --sim       the simulator only, which is quicker
//   node modules/session/engine/build.mjs --android   Android, with the NDK in ANDROID_HOME
import { execFileSync } from "node:child_process";
import { mkdirSync, rmSync } from "node:fs";
import { homedir } from "node:os";
import path from "node:path";
import { fileURLToPath } from "node:url";

const here = path.dirname(fileURLToPath(import.meta.url));
const session = path.resolve(here, "../../../../mobile/modules/session/engine/crate");
const run = (command, args, env) => execFileSync(command, args, { cwd: session, stdio: "inherit", env: { ...process.env, ...env } });
const engine = (target, env) => {
  run("cargo", ["rustc", "--locked", "--release", "--target", target, "--crate-type", "staticlib"], env);
  return path.join(session, "target", target, "release/libmisty_session.a");
};

if (process.argv.includes("--android")) android();
else ios(process.argv.includes("--sim") ? ["aarch64-apple-ios-sim"] : ["aarch64-apple-ios", "aarch64-apple-ios-sim"]);

function ios(targets) {
  const framework = path.resolve(here, "../ios/MistySessionEngine.xcframework");
  const libraries = targets.map((target) => engine(target, { IPHONEOS_DEPLOYMENT_TARGET: "16.4" }));
  rmSync(framework, { recursive: true, force: true });
  run("xcodebuild", [
    "-create-xcframework",
    ...libraries.flatMap((library) => ["-library", library, "-headers", path.join(here, "include")]),
    "-output",
    framework,
  ]);
}

function android() {
  const sdk = process.env.ANDROID_HOME ?? path.join(homedir(), "Library/Android/sdk");
  // The NDK and the oldest Android that React Native builds for.
  const tools = path.join(sdk, "ndk/27.1.12297006/toolchains/llvm/prebuilt/darwin-x86_64/bin");
  const clang = path.join(tools, "aarch64-linux-android24-clang");
  const library = engine("aarch64-linux-android", {
    CC_aarch64_linux_android: clang,
    AR_aarch64_linux_android: path.join(tools, "llvm-ar"),
    CARGO_TARGET_AARCH64_LINUX_ANDROID_LINKER: clang,
  });
  const to = path.resolve(here, "../android/src/main/jniLibs/arm64-v8a");
  mkdirSync(to, { recursive: true });
  run(clang, [
    "-shared", "-O2", "-s", path.join(here, "jni.c"), library, "-lm", "-ldl", "-llog",
    // Only the functions Java calls are left visible. Newer phones have memory pages of 16 KB.
    "-Wl,--exclude-libs,ALL", "-Wl,--gc-sections", "-Wl,-z,max-page-size=16384", "-Wl,--no-undefined",
    "-Wl,-soname,libmisty_session.so", "-o", path.join(to, "libmisty_session.so"),
  ]);
}
