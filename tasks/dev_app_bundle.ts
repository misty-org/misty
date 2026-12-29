import { execFileSync } from "node:child_process";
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
import { installDevelopmentPrograms } from "./agents_program.ts";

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
  const temporary = `${executable}.${process.pid}.tmp`;
  try {
    copyFileSync(binary, temporary, constants.COPYFILE_FICLONE);
    renameSync(temporary, executable);
  } finally {
    rmSync(temporary, { force: true });
  }
  const source = fileURLToPath(new URL("../desktop/src-tauri/", import.meta.url));
  copyFileSync(join(source, "icons", "icon.icns"), join(resources, "icon.icns"));
  const info = JSON.parse(
    execFileSync(
      "/usr/bin/plutil",
      ["-convert", "json", "-o", "-", join(source, "packaging", "Info.plist")],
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
  execFileSync("/usr/bin/plutil", ["-convert", "xml1", "-o", join(contents, "Info.plist"), "-"], {
    input: JSON.stringify(info),
  });
  writeFileSync(join(contents, "PkgInfo"), "APPL????");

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
    for (const helperName of helperNames) {
      const helperBundle = join(frameworksDir, `${helperName}.app`);
      const helperContents = join(helperBundle, "Contents");
      const helperMacOS = join(helperContents, "MacOS");
      mkdirSync(helperMacOS, { recursive: true });
      const helperExec = join(helperMacOS, helperName);
      const helperTmp = `${helperExec}.${process.pid}.tmp`;
      try {
        copyFileSync(helper, helperTmp, constants.COPYFILE_FICLONE);
        renameSync(helperTmp, helperExec);
      } finally {
        rmSync(helperTmp, { force: true });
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
      execFileSync(
        "/usr/bin/plutil",
        ["-convert", "xml1", "-o", join(helperContents, "Info.plist"), "-"],
        { input: JSON.stringify(helperInfo) },
      );
      writeFileSync(join(helperContents, "PkgInfo"), "APPL????");
      helperBundles.push(helperBundle);
    }
  }

  return { bundle, executable, helperBundles };
}
