import { execFileSync } from "node:child_process";
import {
  constants,
  copyFileSync,
  mkdirSync,
  readdirSync,
  renameSync,
  rmSync,
  writeFileSync,
} from "node:fs";
import { basename, dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

export function prepareDevelopmentBundle(binary: string) {
  const name = "Misty";
  const bundle = join(dirname(binary), "misty-dev-apps", `${name}.app`);
  const contents = join(bundle, "Contents");
  const executable = join(contents, "MacOS", "misty-desktop");
  const resources = join(contents, "Resources");
  mkdirSync(dirname(executable), { recursive: true });
  mkdirSync(resources, { recursive: true });

  const prefix = `${basename(executable)}.`;
  for (const entry of readdirSync(dirname(executable))) {
    if (entry.startsWith(prefix) && entry.endsWith(".tmp")) {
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
