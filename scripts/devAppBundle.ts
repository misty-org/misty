import { execFileSync } from "node:child_process";
import { createHash } from "node:crypto";
import {
  constants,
  copyFileSync,
  existsSync,
  lstatSync,
  mkdirSync,
  readFileSync,
  readdirSync,
  renameSync,
  rmSync,
  writeFileSync,
} from "node:fs";
import { homedir } from "node:os";
import { basename, dirname, join } from "node:path";
import { fileURLToPath } from "node:url";
import { installDevelopmentPrograms } from "./agentsProgram.ts";

interface BundleState {
  binary?: string;
  icon?: string;
  helper?: string;
}

function fileFingerprint(path: string): string {
  const stat = lstatSync(path, { bigint: true });
  const meta = `${stat.dev}:${stat.ino}:${stat.mode}:${stat.mtimeNs}:${stat.size}`;
  if (stat.size <= 1024n * 1024n) {
    const hash = createHash("sha256").update(readFileSync(path)).digest("hex");
    return `${meta}:${hash}`;
  }
  return meta;
}

function writeIfChanged(path: string, content: string | Buffer): boolean {
  if (existsSync(path)) {
    const existing = readFileSync(path);
    const next = typeof content === "string" ? Buffer.from(content) : content;
    if (existing.equals(next)) return false;
  }
  writeFileSync(path, content);
  return true;
}

function readBundleState(path: string): BundleState {
  if (!existsSync(path)) return {};
  try {
    return JSON.parse(readFileSync(path, "utf8")) as BundleState;
  } catch {
    return {};
  }
}

export function prepareDevelopmentBundle(binary: string, workers?: string) {
  const name = "Misty";
  const apps = join(dirname(binary), "misty-dev-apps");
  const bundle = join(apps, `${name}.app`);
  const contents = join(bundle, "Contents");
  const executable = join(contents, "MacOS", "misty-desktop");
  const resources = join(contents, "Resources");
  // Never follow a linked generated directory while removing stale files.
  for (const directory of [apps, bundle, contents, dirname(executable), resources]) {
    const current = lstatSync(directory, { throwIfNoEntry: false });
    if (!current) mkdirSync(directory);
    else if (!current.isDirectory())
      throw new Error(`Invalid development directory at ${directory}.`);
  }
  installDevelopmentPrograms(binary, workers);

  const statePath = join(apps, ".misty-dev-bundle-state.json");
  const state = readBundleState(statePath);
  const nextState: BundleState = { ...state };
  let stateChanged = false;

  const prefix = `${basename(executable)}.`;
  for (const entry of readdirSync(dirname(executable))) {
    // This generated development bundle must contain only the desktop
    // executable. Old nested workers shadow the verified build directory
    // workers and change the host's handoff path across reloads.
    if (
      entry === "misty-agents" ||
      (entry.startsWith(prefix) && entry.endsWith(".tmp"))
    ) {
      rmSync(join(dirname(executable), entry), { force: true });
    }
  }
  const binaryFingerprint = fileFingerprint(binary);
  if (!existsSync(executable) || state.binary !== binaryFingerprint) {
    const temporary = `${executable}.${process.pid}.tmp`;
    try {
      copyFileSync(binary, temporary, constants.COPYFILE_FICLONE);
      renameSync(temporary, executable);
    } finally {
      rmSync(temporary, { force: true });
    }
    nextState.binary = binaryFingerprint;
    stateChanged = true;
  }
  const source = fileURLToPath(new URL("../desktop/src-tauri/", import.meta.url));
  const iconSrc = join(source, "icons", "icon.icns");
  const iconDst = join(resources, "icon.icns");
  const iconFingerprint = fileFingerprint(iconSrc);
  if (!existsSync(iconDst) || state.icon !== iconFingerprint) {
    copyFileSync(iconSrc, iconDst);
    nextState.icon = iconFingerprint;
    stateChanged = true;
  }
  const packagingDesktop = fileURLToPath(new URL("../packaging/desktop/", import.meta.url));
  const info = JSON.parse(
    execFileSync(
      "/usr/bin/plutil",
      ["-convert", "json", "-o", "-", join(packagingDesktop, "Info.plist")],
      {
        encoding: "utf8",
      },
    ),
  );
  Object.assign(info, {
    CFBundleName: name,
    CFBundleDisplayName: name,
    CFBundleExecutable: "misty-desktop",
    CFBundleIdentifier: "com.mistysys.desktop",
    CFBundlePackageType: "APPL",
    CFBundleInfoDictionaryVersion: "6.0",
    CFBundleVersion: "1",
    CFBundleShortVersionString: "0.1.0",
    CFBundleIconFile: "icon.icns",
    NSHighResolutionCapable: true,
  });
  const infoPlistXml = execFileSync("/usr/bin/plutil", ["-convert", "xml1", "-o", "-", "-"], {
    input: JSON.stringify(info),
  });
  writeIfChanged(join(contents, "Info.plist"), infoPlistXml);
  writeIfChanged(join(contents, "PkgInfo"), "APPL????");

  const helperBundles: string[] = [];
  const cefDir = process.env.CEF_PATH || join(homedir(), ".local", "share", "cef");
  const cefFrameworkSrc = join(cefDir, "Chromium Embedded Framework.framework");
  if (existsSync(cefFrameworkSrc)) {
    const helper = join(dirname(binary), "misty-cef-helper");
    if (!existsSync(helper)) throw new Error(`The Chromium helper is missing at ${helper}.`);
    const frameworksDir = join(contents, "Frameworks");
    mkdirSync(frameworksDir, { recursive: true });
    const cefFrameworkDst = join(frameworksDir, "Chromium Embedded Framework.framework");
    const stampSrc = join(cefDir, ".misty-cef-sha256");
    // Keep the stamp outside the signed .app bundle; codesign rejects non-code files inside Contents/Frameworks/.
    const staleFrameworksStamp = join(frameworksDir, ".misty-cef-sha256");
    if (existsSync(staleFrameworksStamp)) rmSync(staleFrameworksStamp, { force: true });
    const stampDst = join(apps, ".misty-cef-sha256");
    const wantedStamp = existsSync(stampSrc) ? readFileSync(stampSrc, "utf8").trim() : "";
    const currentStamp = existsSync(stampDst) ? readFileSync(stampDst, "utf8").trim() : "";
    if (!existsSync(cefFrameworkDst) || (wantedStamp && wantedStamp !== currentStamp)) {
      rmSync(cefFrameworkDst, { recursive: true, force: true });
      execFileSync("/bin/cp", ["-cR", cefFrameworkSrc, cefFrameworkDst], { stdio: "pipe" });
      if (wantedStamp) writeFileSync(stampDst, `${wantedStamp}\n`);
    }
    // Chromium finds its helpers by the program's name, not the app's. With any
    // other name its sandbox can't start and it ends the whole app.
    const program = basename(executable);
    const helperNames = [
      `${program} Helper`,
      `${program} Helper (GPU)`,
      `${program} Helper (Renderer)`,
      `${program} Helper (Plugin)`,
      `${program} Helper (Alerts)`,
    ];
    for (const entry of readdirSync(frameworksDir)) {
      if (/ Helper(?: \(\w+\))?\.app$/.test(entry) && !helperNames.includes(entry.slice(0, -4)))
        rmSync(join(frameworksDir, entry), { recursive: true, force: true });
    }
    const helperFingerprint = fileFingerprint(helper);
    for (const helperName of helperNames) {
      const helperBundle = join(frameworksDir, `${helperName}.app`);
      const helperContents = join(helperBundle, "Contents");
      const helperMacOS = join(helperContents, "MacOS");
      mkdirSync(helperMacOS, { recursive: true });
      const helperExec = join(helperMacOS, helperName);
      if (!existsSync(helperExec) || state.helper !== helperFingerprint) {
        const helperTmp = `${helperExec}.${process.pid}.tmp`;
        try {
          copyFileSync(helper, helperTmp, constants.COPYFILE_FICLONE);
          renameSync(helperTmp, helperExec);
        } finally {
          rmSync(helperTmp, { force: true });
        }
        nextState.helper = helperFingerprint;
        stateChanged = true;
      }
      const helperInfo = {
        CFBundleName: helperName,
        CFBundleDisplayName: helperName,
        CFBundleExecutable: helperName,
        CFBundleIdentifier: "com.mistysys.desktop.helper",
        CFBundlePackageType: "APPL",
        CFBundleInfoDictionaryVersion: "6.0",
        CFBundleVersion: "1",
        CFBundleShortVersionString: "0.1.0",
        LSUIElement: "1",
      };
      const helperPlistXml = execFileSync("/usr/bin/plutil", ["-convert", "xml1", "-o", "-", "-"], {
        input: JSON.stringify(helperInfo),
      });
      writeIfChanged(join(helperContents, "Info.plist"), helperPlistXml);
      writeIfChanged(join(helperContents, "PkgInfo"), "APPL????");
      helperBundles.push(helperBundle);
    }
  }

  if (stateChanged) {
    writeFileSync(statePath, `${JSON.stringify(nextState, null, 2)}\n`);
  }

  return { bundle, executable, helperBundles };
}
