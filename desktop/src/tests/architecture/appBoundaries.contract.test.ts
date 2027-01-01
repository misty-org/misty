import { readFileSync } from "node:fs";
import { describe, expect, it } from "vitest";

import { desktopPath, importedPath, sourcePath, walk } from "./repositoryPolicy";

const sourceFiles = walk("src", new Set([".ts", ".tsx", ".mts"]))
  .map(desktopPath)
  .filter((file) => !/\.test\.tsx?$/.test(file));

const importSpec = /(?:\bfrom\s*|\bimport\s*\(\s*|\bimport\s+)(["'])([^"']+)\1/g;

describe("app boundaries contract", () => {
  it("keeps features/ from importing the desktop shell", () => {
    const imports = sourceFiles
      .filter((file) => file.startsWith("src/features/"))
      .flatMap((file) =>
        [...readFileSync(sourcePath(file), "utf8").matchAll(importSpec)].map((match) => ({
          file,
          path: importedPath(file, match[2]),
        })),
      );
    expect(imports.some(({ path }) => path?.startsWith("src/app/"))).toBe(true);
    const failures = imports
      .filter(({ path }) => path?.startsWith("src/app/desktop-shell"))
      .map(({ file, path }) => `${file} -> ${path}`);
    expect(failures).toEqual([]);
  });
});
