import { spawn } from "node:child_process";
import { createHash } from "node:crypto";
import { existsSync, lstatSync, readFileSync, writeFileSync } from "node:fs";
import { execve } from "node:process";
import { basename, dirname, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";
import { signDevelopmentBinary } from "./devSigning.ts";
import { prepareDevelopmentBundle } from "./devAppBundle.ts";
import { buildAgentsProgram } from "./agentsProgram.ts";

function statRevision(path: string): string {
  const stat = lstatSync(path, { throwIfNoEntry: false, bigint: true });
  if (!stat) return "missing";
  return `${stat.dev}:${stat.ino}:${stat.mode}:${stat.mtimeNs}:${stat.size}`;
}

function sha256File(path: string): string {
  if (!existsSync(path)) return "missing";
  return createHash("sha256").update(readFileSync(path)).digest("hex");
}

function signingFingerprint(
  app: { bundle: string; executable: string; helperBundles: string[] },
  identity: string,
  entitlements: string,
  helperEntitlements: string,
): string {
  const apps = dirname(app.bundle);
  const contents = join(app.bundle, "Contents");
  const payload = {
    identity: identity.toLowerCase(),
    entitlements: sha256File(entitlements),
    helperEntitlements: sha256File(helperEntitlements),
    cefStamp: sha256File(join(apps, ".misty-cef-sha256")),
    executable: statRevision(app.executable),
    infoPlist: statRevision(join(contents, "Info.plist")),
    pkgInfo: statRevision(join(contents, "PkgInfo")),
    icon: statRevision(join(contents, "Resources", "icon.icns")),
    codeResources: statRevision(join(contents, "_CodeSignature", "CodeResources")),
    helpers: app.helperBundles.map((helperBundle) => {
      const name = basename(helperBundle, ".app");
      const helperContents = join(helperBundle, "Contents");
      return {
        name,
        executable: statRevision(join(helperContents, "MacOS", name)),
        infoPlist: statRevision(join(helperContents, "Info.plist")),
        codeResources: statRevision(join(helperContents, "_CodeSignature", "CodeResources")),
      };
    }),
  };
  return createHash("sha256").update(JSON.stringify(payload)).digest("hex");
}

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
  // Tauri only rebuilds the app on a reload, so its background program is rebuilt here. Cargo skips it when nothing
  // changed. What Cargo and Tauri say about the app is left out, since it would rebuild the program's C code.
  const environmentForApp = { ...process.env };
  for (const name of Object.keys(process.env))
    if (/^(CARGO_(PKG|MANIFEST)_|TAURI_|OUT_DIR$|MACOSX_DEPLOYMENT_TARGET$)/.test(name))
      delete process.env[name];
  const folder = basename(dirname(dirname(binary)));
  // With the browser's helper, as the launcher builds it: another set of packages would compile Office again.
  buildAgentsProgram(folder === "target" ? ["dev"] : ["dev", "--target", folder], false, {
    includeCefHelper: true,
  });
  const app = prepareDevelopmentBundle(binary);
  const entitlements = fileURLToPath(
    new URL("../packaging/desktop/Entitlements.plist", import.meta.url),
  );
  const helperEntitlements = fileURLToPath(
    new URL("../packaging/desktop/Entitlements.helper.plist", import.meta.url),
  );
  const signStampPath = join(dirname(app.bundle), ".misty-dev-signed.sha256");
  const currentStamp = existsSync(signStampPath) ? readFileSync(signStampPath, "utf8").trim() : "";
  const before = signingFingerprint(app, identity, entitlements, helperEntitlements);
  if (!currentStamp || currentStamp !== before) {
    for (const helper of app.helperBundles) {
      signDevelopmentBinary(helper, identity, helperEntitlements);
    }
    signDevelopmentBinary(app.bundle, identity, entitlements);
    const after = signingFingerprint(app, identity, entitlements, helperEntitlements);
    writeFileSync(signStampPath, `${after}\n`);
    // A fresh binary was built and signed: prune superseded builds & old
    // incremental sessions in the background without blocking app launch.
    const cleanup = fileURLToPath(new URL("./replaceOldBuilds.ts", import.meta.url));
    spawn(process.execPath, [cleanup], { detached: true, stdio: "ignore" }).unref();
  }
  const environment = Object.fromEntries(
    Object.entries(environmentForApp).filter(
      (entry): entry is [string, string] => entry[1] !== undefined,
    ),
  );
  execve(app.executable, [app.executable, ...args], environment);
} catch (error) {
  console.error(error instanceof Error ? error.message : error);
  process.exitCode = 1;
}
