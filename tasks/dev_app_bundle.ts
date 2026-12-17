import { execFileSync } from "node:child_process";
import {
  constants,
  copyFileSync,
  lstatSync,
  mkdirSync,
  readdirSync,
  renameSync,
  rmSync,
  writeFileSync,
} from "node:fs";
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
      entry === "misty-tui" ||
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
  const source = fileURLToPath(new URL("../src-tauri/", import.meta.url));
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
  return { bundle, executable };
}
