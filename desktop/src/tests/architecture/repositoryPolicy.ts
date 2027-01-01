import { existsSync, readFileSync, readdirSync } from "node:fs";
import { dirname, extname, join, posix, relative, resolve } from "node:path";

// The app's code is in desktop/, so the paths in these tests start there.
export const desktopRoot = resolve(process.cwd(), "desktop");

export function sourcePath(path: string): string {
  return resolve(desktopRoot, path);
}

export function desktopPath(path: string): string {
  return relative(desktopRoot, path).split("\\").join("/");
}

const aliases = Object.entries({
  "@api/": "src/api/",
  "@app/": "src/app/",
  "@shell/": "src/app/desktop-shell/DesktopLayout/",
  "@features/": "src/features/",
  "@shared/": "src/shared/",
  "@/": "src/",
});

/** The file of the app that an import in `file` names, or null when it names a package. */
export function importedPath(file: string, spec: string): string | null {
  if (spec.startsWith(".")) return posix.normalize(posix.join(dirname(file), spec));
  const alias = aliases.find(([name]) => spec.startsWith(name));
  return alias ? alias[1] + spec.slice(alias[0].length) : null;
}

export function lineCount(path: string): number {
  const text = readFileSync(path, "utf8");
  return text.length === 0 ? 0 : text.split(/\r?\n/).length - (text.endsWith("\n") ? 1 : 0);
}

export function walk(
  root: string,
  extensions: ReadonlySet<string>,
  ignoredDirectories = new Set(["dist", "gen", "node_modules", "target"]),
): string[] {
  const directory = sourcePath(root);
  if (!existsSync(directory)) return [];
  const paths: string[] = [];
  for (const entry of readdirSync(directory, { withFileTypes: true })) {
    if (entry.name.startsWith(".") || (entry.isDirectory() && ignoredDirectories.has(entry.name))) {
      continue;
    }
    const path = resolve(directory, entry.name);
    if (entry.isDirectory()) paths.push(...walk(desktopPath(path), extensions, ignoredDirectories));
    else if (entry.isFile() && extensions.has(extname(entry.name))) paths.push(path);
  }
  return paths;
}

export function walkAppCrate(root: string, extensions: ReadonlySet<string>): string[] {
  const insideOtherPackage = (path: string) => {
    for (
      let folder = dirname(path);
      folder.startsWith(sourcePath(root));
      folder = dirname(folder)
    ) {
      if (existsSync(join(folder, "Cargo.toml"))) return true;
    }
    return false;
  };
  return walk(root, extensions).filter((path) => !insideOtherPackage(path));
}
